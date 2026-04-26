pub mod commands;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "keplr",
    about = "Encrypted distributed backup using Shamir's Secret Sharing"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    Init,
    Shard {
        file: PathBuf,
        #[arg(short = 't', long, default_value_t = 2)]
        threshold: u8,
        #[arg(short = 'n', long, default_value_t = 3)]
        total_shards: u8,
    },
    Recover {
        file_id: String,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    List,
    Status,
}

impl Cli {
    pub async fn run(self) -> Result<()> {
        match self.command {
            Some(Command::Init) => commands::init::run().await,
            Some(Command::Shard {
                file,
                threshold,
                total_shards,
            }) => commands::shard::run(file, threshold, total_shards).await,
            Some(Command::Recover { file_id, output }) => {
                let _ = (file_id, output);
                println!("recover command not implemented yet");
                Ok(())
            }
            Some(Command::List) => {
                println!("list command not implemented yet");
                Ok(())
            }
            Some(Command::Status) => {
                println!("status command not implemented yet");
                Ok(())
            }
            None => {
                println!("keplr bootstrap");
                Ok(())
            }
        }
    }
}
