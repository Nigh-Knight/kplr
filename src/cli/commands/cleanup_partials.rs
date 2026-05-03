use anyhow::Result;
use colored::Colorize;

use crate::providers::load_provider;
use crate::storage::config::{config_file_path_async, manifest_path_async, Config};
use crate::storage::manifest::Manifest;

pub async fn run() -> Result<()> {
    let _config = Config::load_async(&config_file_path_async().await?).await?;
    let manifest_path = manifest_path_async().await?;
    let manifest = Manifest::open(&manifest_path)?;

    let partials = manifest.get_uploading_files()?;
    if partials.is_empty() {
        println!("No partial uploads found.");
        return Ok(());
    }

    println!("Found {} partial upload(s):", partials.len());
    for file in &partials {
        println!("  {} {}", &file.id[..8], file.original_name);
    }

    let mut cleaned = 0usize;
    let mut errors = 0usize;

    for file in &partials {
        let fragments = manifest.get_fragments(&file.id)?;
        let mut file_errors = 0usize;

        for fragment in &fragments {
            match load_provider(&fragment.provider).await {
                Ok(provider) => match provider.delete(&fragment.provider_file_id).await {
                    Ok(()) => {
                        manifest.delete_fragment(&fragment.id)?;
                    }
                    Err(err) => {
                        eprintln!(
                            "  {} failed to delete fragment {} from {}: {err}",
                            "warn:".yellow(),
                            &fragment.id[..8],
                            fragment.provider
                        );
                        file_errors += 1;
                    }
                },
                Err(err) => {
                    eprintln!(
                        "  {} could not load provider {}: {err}",
                        "warn:".yellow(),
                        fragment.provider
                    );
                    file_errors += 1;
                }
            }
        }

        if file_errors == 0 {
            manifest.delete_file(&file.id)?;
            println!("  {} cleaned {}", "ok:".green(), file.original_name);
            cleaned += 1;
        } else {
            errors += 1;
            eprintln!(
                "  {} skipped manifest removal for {} due to {} error(s)",
                "warn:".yellow(),
                file.original_name,
                file_errors
            );
        }
    }

    if errors > 0 {
        eprintln!(
            "{} {cleaned} cleaned, {errors} had errors (re-run to retry)",
            "Done:".yellow()
        );
    } else {
        println!("{} {cleaned} partial upload(s) cleaned up.", "Done:".green());
    }

    Ok(())
}
