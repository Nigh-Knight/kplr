pub mod commands;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "keplr",
    about = "Encrypted distributed backup using Shamir's Secret Sharing",
    arg_required_else_help = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// First-time setup
    Init,
    /// Remove partially uploaded shard records and remote fragments
    CleanupPartials,
    /// Encrypt and distribute one or more files across providers
    Shard {
        /// Files to shard; shell-expanded paths and glob patterns such as *.mp4 are supported
        files: Vec<PathBuf>,
        /// Fragment threshold required for recovery
        #[arg(short = 't', long, default_value_t = 2)]
        threshold: u8,
        /// Total number of fragments to create
        #[arg(short = 'n', long, default_value_t = 3)]
        total_shards: u8,
        /// Delete each local source file after successful upload and manifest write
        #[arg(long)]
        delete_after_upload: bool,
    },
    /// Recover a previously sharded file
    Recover {
        /// File ID from `keplr list`
        file_id: String,
        /// Output path for the recovered file
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// List backed-up files
    List,
    /// Check provider health and capacity
    Status,
}

impl Cli {
    pub async fn run(self) -> Result<()> {
        match self.command {
            Some(Command::Init) => commands::init::run().await,
            Some(Command::CleanupPartials) => commands::cleanup_partials::run().await,
            Some(Command::Shard {
                files,
                threshold,
                total_shards,
                delete_after_upload,
            }) => commands::shard::run(files, threshold, total_shards, delete_after_upload).await,
            Some(Command::Recover { file_id, output }) => {
                commands::recover::run(file_id, output).await
            }
            Some(Command::List) => commands::list::run().await,
            Some(Command::Status) => commands::status::run().await,
            None => Ok(()),
        }
    }
}
