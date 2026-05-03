pub mod commands;
pub mod prompts;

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
    /// Encrypt and distribute one or more files across providers
    Shard {
        /// Files or directories to shard; directories are expanded recursively and glob patterns such as *.mp4 are supported
        files: Vec<PathBuf>,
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
    List {
        /// Directory prefix to expand (shows individual files); use '.' for ungrouped/bare files
        prefix: Option<String>,
    },
    /// Check provider health and capacity
    Status,
    /// Delete one or more backed-up files from all providers and the manifest
    Delete {
        /// File IDs from `keplr list` (prefixes are sufficient)
        file_ids: Vec<String>,
    },
    /// Delete fragments from incomplete uploads and remove them from the manifest
    CleanupPartials,
}

impl Cli {
    pub async fn run(self) -> Result<()> {
        match self.command {
            Some(Command::Init) => commands::init::run().await,
            Some(Command::Shard {
                files,
                delete_after_upload,
            }) => commands::shard::run(files, delete_after_upload).await,
            Some(Command::Recover { file_id, output }) => {
                commands::recover::run(file_id, output).await
            }
            Some(Command::List { prefix }) => commands::list::run(prefix).await,
            Some(Command::Status) => commands::status::run().await,
            Some(Command::Delete { file_ids }) => commands::delete::run(file_ids).await,
            Some(Command::CleanupPartials) => commands::cleanup_partials::run().await,
            None => Ok(()),
        }
    }
}
