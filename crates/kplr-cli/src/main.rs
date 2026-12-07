mod cli;
mod dev_server;
mod local_files;
mod tui;

use clap::Parser;
use cli::{Cli, Command};
use kplr_core::{Confidentiality, Engine, Policy, Redundancy};
use kplr_transport::ConnectionConfig;
use std::{path::Path, time::Duration};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
type AppResult<T> = Result<T, String>;

fn safe_error(error: kplr_core::Error) -> String {
    use kplr_core::Error;
    match error {
        Error::NotFound => "Not found. Check the ID and explicit config; initialize only a new vault.".into(),
        Error::Conflict => "Catalog conflict. Reload current state before retrying; originals were retained.".into(),
        Error::Unauthorized => "Provider denied access. Check the private configuration.".into(),
        Error::Quota => "Provider storage quota reached. Free capacity or choose another provider.".into(),
        Error::RateLimited => "Provider rate limited this request. Wait before an explicit retry.".into(),
        Error::Unavailable => "Provider unavailable. Check connectivity and retry; no live health is assumed.".into(),
        Error::Integrity => "Integrity verification failed. Keep every source copy and check recovery providers.".into(),
        Error::Invalid(_) => "Invalid request or configuration. Check IDs, policy, independent placement and recovery settings.".into(),
    }
}
fn file_error(action: &str, error: std::io::Error) -> String {
    use std::io::ErrorKind;
    let detail = match error.kind() {
        ErrorKind::AlreadyExists => "path already exists; choose a new path (nothing overwritten)",
        ErrorKind::NotFound => "path or parent directory is missing",
        ErrorKind::PermissionDenied => "permission denied",
        _ => {
            "file is not safely accessible, exceeds its limit, has unsafe permissions, or IO failed"
        }
    };
    format!("{action}: {detail}.")
}
async fn bounded<T>(
    future: impl std::future::Future<Output = kplr_core::Result<T>>,
) -> AppResult<T> {
    tokio::time::timeout(REQUEST_TIMEOUT, future).await
        .map_err(|_| "Request timed out after 120s. Completion is unknown; reload catalog/jobs before retrying.".to_owned())?
        .map_err(safe_error)
}
fn config_path(cli: &Cli) -> AppResult<&Path> {
    cli.config.as_deref().ok_or_else(|| {
        "Supply --config PATH or KPLR_DEV_CONFIG; there is no implicit or legacy config.".into()
    })
}
fn read_config(path: &Path) -> AppResult<ConnectionConfig> {
    let bytes = local_files::read_bounded(path, local_files::MAX_CONFIG, true)
        .map_err(|e| file_error("Read private config (0600 required)", e))?;
    serde_json::from_slice(&bytes).map_err(|_| {
        "Invalid config JSON. See docs/INTERFACES.md; config contents are never logged.".into()
    })
}
fn json(value: &impl serde::Serialize) -> AppResult<()> {
    println!(
        "{}",
        serde_json::to_string_pretty(value).map_err(|_| "Could not serialize result.")?
    );
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if tui::keyboard_probe_requested() {
        std::process::exit(if tui::keyboard_probe() { 0 } else { 1 });
    }
    if let Err(error) = run(Cli::parse()).await {
        eprintln!("kplr: {error}");
        std::process::exit(1);
    }
}

async fn run(cli: Cli) -> AppResult<()> {
    if let Command::DevServer { data, port } = &cli.command {
        return dev_server::serve(data.clone(), *port).await.map_err(|e| {
            // Server errors describe only explicit local IO; do not print supplied paths.
            format!("Development server: {}.", dev_server::startup_error(&e))
        });
    }
    let path = config_path(&cli)?;
    if let Command::Init { dev_url } = &cli.command {
        validate_dev_url(dev_url)?;
        let config = kplr_transport::dev_config(dev_url, kplr_core::generate_key());
        let engine = config.engine().map_err(safe_error)?;
        let bytes = serde_json::to_vec_pretty(&config)
            .map_err(|_| "Could not serialize private config.")?;
        let file = local_files::create_private(path).map_err(|e| file_error("Create config", e))?;
        local_files::persist(file, path, &bytes).map_err(|e| file_error("Persist config", e))?;
        eprintln!("Private config saved exclusively. Save an independent recovery copy of this config/key. Do not commit it.");
        eprintln!("Initializing absent catalog (120s timeout)...");
        bounded(engine.initialize()).await.map_err(|e| format!("{e} Config/key retained; do not delete it. Inspect this configuration before retrying."))?;
        println!("Catalog initialized. Run backup-catalog after updates. Local provider folders are simulated domains, not independent backups.");
        return Ok(());
    }
    let config = read_config(path)?;
    let engine = config.engine().map_err(safe_error)?;
    if matches!(cli.command, Command::Tui) {
        return tui::run(engine, &config).await;
    }
    eprintln!("Working with the explicit configuration (each remote step has a 120s timeout)...");
    match cli.command {
        Command::List => {
            let catalog = bounded(engine.snapshot()).await?;
            println!("ID\tBYTES\tRECORDED HEALTH\tNAME");
            for file in catalog.files {
                println!(
                    "{}\t{}\t{}\t{}",
                    local_files::text(&file.id),
                    file.size,
                    local_files::text(&file.health),
                    local_files::text(&file.name)
                );
            }
        }
        Command::Upload {
            path,
            single,
            plain,
        } => {
            let bytes = local_files::read_bounded(&path, local_files::MAX_UPLOAD, false)
                .map_err(|e| file_error("Read upload (regular files up to 32 MiB)", e))?;
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or("Upload filename must be valid UTF-8.")?
                .to_owned();
            let mut policy = Policy::default();
            if single {
                policy.redundancy = Redundancy::Single;
            }
            if plain {
                policy.confidentiality = Confidentiality::Plain;
            }
            let id = bounded(engine.upload(name, &bytes, policy)).await?;
            println!("Uploaded file {}. Original retained. Verify recovery and save a catalog copy before considering any manual cleanup.", local_files::text(&id));
        }
        Command::Recover { id, output } => {
            recover(&engine, &id, &output).await?;
            println!("Exact bytes recovered to a newly created private output. Original retained.");
        }
        Command::Verify { id } => {
            let ids = match id {
                Some(id) => vec![id],
                None => bounded(engine.snapshot())
                    .await?
                    .files
                    .into_iter()
                    .map(|file| file.id)
                    .collect(),
            };
            let count = ids.len();
            for (index, id) in ids.iter().enumerate() {
                eprintln!("Verifying {} of {count}...", index + 1);
                let result = bounded(engine.verify(id)).await?;
                println!(
                    "{}: recoverable={} available={}/{} checked_at_ms={}",
                    local_files::text(&result.file_id),
                    result.recoverable,
                    result.available,
                    result.expected,
                    result.checked_at_ms
                );
            }
        }
        Command::Health => {
            let catalog = bounded(engine.snapshot()).await?;
            println!(
                "Recorded evidence only; not a live probe. Past verification can become stale."
            );
            println!(
                "Catalog revision: {} | Recovery copy timestamp: {:?}",
                catalog.revision, catalog.recovery_copy_at_ms
            );
            for file in catalog.files {
                println!(
                    "{}: {} | verified_at_ms={:?}",
                    local_files::text(&file.id),
                    local_files::text(&file.health),
                    file.verified_at_ms
                );
            }
            println!("Jobs advance only during `run`, `run --watch`, or explicit foreground actions. Local domains are simulated.");
        }
        Command::Jobs => {
            let catalog = bounded(engine.snapshot()).await?;
            println!("JOB\tFILE\tSTATE\tDUE MS\tATTEMPTS\tRETIRE SOURCE");
            for job in catalog.jobs {
                println!(
                    "{}\t{}\t{:?}\t{}\t{}\t{}",
                    local_files::text(&job.id),
                    local_files::text(&job.file_id),
                    job.state,
                    job.not_before_ms,
                    job.attempts,
                    job.retire_source
                );
            }
        }
        Command::Rotate {
            id,
            to,
            after_seconds,
            retire_source,
        } => {
            let due = after_seconds
                .checked_mul(1000)
                .and_then(|n| kplr_core::now_ms().checked_add(n))
                .ok_or("Rotation delay is too large.")?;
            let job = bounded(engine.schedule_rotation(&id, &to, due, retire_source)).await?;
            println!("Scheduled job {}. Run foreground work with `run` or `run --watch`; source retirement={retire_source}.", local_files::text(&job));
        }
        Command::Run { watch } => loop {
            let count = bounded(engine.run_jobs(kplr_core::now_ms())).await?;
            println!("Job progression pass completed: {count} advanced. Always-on execution is not configured.");
            if !watch {
                break;
            }
            tokio::select! { _ = tokio::signal::ctrl_c() => break, _ = tokio::time::sleep(Duration::from_secs(2)) => {} }
        },
        Command::Retry { id } => {
            bounded(engine.retry_job(&id)).await?;
            println!("Retry recorded. Use `run` to advance work.");
        }
        Command::BackupCatalog => {
            bounded(engine.backup_catalog()).await?;
            println!("Encrypted recovery catalog copy saved. Keep an independent copy of the private config/key.");
        }
        Command::RestoreCatalog => {
            bounded(engine.restore_catalog()).await?;
            println!(
                "Primary catalog restored from authenticated recovery copy. Verify files next."
            );
        }
        Command::Diagnostics => json(&bounded(engine.diagnostics()).await?)?,
        Command::Logs { json: machine } => {
            let catalog = bounded(engine.snapshot()).await?;
            if machine {
                json(&serde_json::json!({"events":catalog.events,"reports":catalog.reports}))?;
            } else {
                for event in catalog.events {
                    println!(
                        "{} [{}] {}",
                        event.at_ms,
                        local_files::text(&event.level),
                        local_files::text(&event.code)
                    );
                }
                for report in catalog.reports {
                    println!("Report {} at {}: {} files; {} unavailable, {} degraded, {} unverified; {} failed jobs",local_files::text(&report.id),report.at_ms,report.files,report.unavailable,report.degraded,report.unknown,report.failed_jobs);
                }
            }
        }
        Command::Rename { id, name } => {
            bounded(engine.rename(&id, name)).await?;
            println!("Catalog name updated; stored content unchanged.");
        }
        Command::Tui | Command::Init { .. } | Command::DevServer { .. } => unreachable!(),
    }
    Ok(())
}

async fn recover(engine: &Engine, id: &str, output: &Path) -> AppResult<()> {
    let file = local_files::create_private(output)
        .map_err(|e| file_error("Reserve NEW recovery output", e))?;
    let bytes = bounded(engine.download(id)).await.map_err(|e| {
        format!("{e} Reserved output is empty; inspect it and choose a new output path.")
    })?;
    local_files::persist(file, output, &bytes)
        .map_err(|e| file_error("Write recovery output (may be partial; inspect it)", e))
}
fn validate_dev_url(value: &str) -> AppResult<()> {
    let url = url::Url::parse(value).map_err(|_| "Invalid development URL.")?;
    if !matches!(url.scheme(), "http" | "https")
        || !matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
    {
        return Err("--dev-url must be a loopback http(s) origin with no credentials, path, query or fragment.".into());
    }
    Ok(())
}
