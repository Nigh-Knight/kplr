use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "kplr",
    version,
    about = "A metadata-first file library with explicit protection and byte-exact recovery",
    long_about = "Manage a shared encrypted catalog through native or loopback development providers.\nNo implicit configuration, no automatic source deletion, no content previews.",
    after_help = "Safe local start:\n  kplr dev-server --data .dev/store --port 8787\n  kplr --config .dev/client.json init --dev-url http://127.0.0.1:8787\n  kplr --config .dev/client.json tui\n\nDevelopment provider folders simulate failure domains; they are not independent backups.\nSave the config/key separately. Upload success is not permission to delete originals."
)]
pub struct Cli {
    /// Explicit private JSON config; alternatively set KPLR_DEV_CONFIG. No legacy defaults.
    #[arg(long, env = "KPLR_DEV_CONFIG", global = true, value_name = "PATH")]
    pub config: Option<PathBuf>,
    #[command(subcommand)]
    pub command: Command,
}
#[derive(Subcommand)]
pub enum Command {
    /// Serve an explicitly isolated development directory on IPv4 loopback only.
    DevServer {
        /// Empty/new directory, or an existing store with a valid .kplr-dev-store marker.
        #[arg(long)]
        data: PathBuf,
        #[arg(long, default_value_t = 8787)]
        port: u16,
    },
    /// Exclusively create a 0600 config/key and initialize an absent remote catalog.
    Init {
        #[arg(long, value_name = "LOOPBACK_URL")]
        dev_url: String,
    },
    /// Open the integrated keyboard-driven library, providers, jobs, health and logs.
    Tui,
    /// List file IDs, sizes, recorded health and names.
    List,
    /// Upload a regular file (maximum 32 MiB). The original is never removed.
    Upload {
        path: PathBuf,
        /// One copy instead of 2-data + 1-parity protection.
        #[arg(long)]
        single: bool,
        /// Store content unencrypted; the metadata catalog remains encrypted.
        #[arg(long)]
        plain: bool,
    },
    /// Recover exact bytes to a NEW output file. Never overwrite an existing path.
    Recover {
        id: String,
        #[arg(long)]
        output: PathBuf,
    },
    /// Read, reconstruct and hash one file, or all files when ID is omitted.
    Verify { id: Option<String> },
    /// Show recorded evidence and its age; this is not a live provider probe.
    Health,
    /// Show durable rotation jobs, including failed/retryable work.
    Jobs,
    /// Schedule one source-provider shard per chunk to an independent spare provider.
    Rotate {
        id: String,
        #[arg(long, value_name = "PROVIDER")]
        to: String,
        #[arg(long, default_value_t = 0)]
        after_seconds: u64,
        /// Retire source objects only after destination verification and placement publication.
        #[arg(long)]
        retire_source: bool,
    },
    /// Advance each due durable job one step. --watch runs only while this process is open.
    Run {
        #[arg(long)]
        watch: bool,
    },
    /// Explicitly retry a failed job from its durable checkpoint.
    Retry { id: String },
    /// Write an encrypted recovery catalog copy to the configured recovery provider.
    BackupCatalog,
    /// Restore an authenticated catalog copy ONLY when the primary catalog is absent.
    RestoreCatalog,
    /// Emit redacted diagnostic JSON (no filenames, keys, URLs or credentials).
    Diagnostics,
    /// Read redacted durable events and saved diagnostic summaries from this library.
    Logs {
        #[arg(long)]
        json: bool,
    },
    /// Rename catalog metadata without changing stored content.
    Rename { id: String, name: String },
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clap_contract_and_help() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
        for args in [
            vec![
                "kplr",
                "--config",
                "test.json",
                "init",
                "--dev-url",
                "http://127.0.0.1:8787",
            ],
            vec!["kplr", "dev-server", "--data", "test", "--port", "0"],
            vec!["kplr", "recover", "id", "--output", "new"],
            vec!["kplr", "rotate", "id", "--to", "spare", "--retire-source"],
            vec!["kplr", "upload", "test", "--plain", "--single"],
            vec!["kplr", "run", "--watch"],
        ] {
            assert!(Cli::try_parse_from(args).is_ok());
        }
        assert!(Cli::try_parse_from(["kplr", "recover", "id"]).is_err());
        assert!(Cli::try_parse_from(["kplr", "init"]).is_err());
        assert!(Cli::try_parse_from([
            "kplr",
            "rotate",
            "id",
            "--to",
            "x",
            "--after-seconds",
            "-1"
        ])
        .is_err());
        let help = Cli::command().render_long_help().to_string();
        assert!(help.contains("KPLR_DEV_CONFIG"));
        assert!(help.contains("not independent backups"));
    }
}
