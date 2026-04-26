pub mod commands;

use anyhow::Result;
use clap::{Parser, Subcommand};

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
    Shard,
    Recover,
    List,
    Status,
}

impl Cli {
    pub async fn run(self) -> Result<()> {
        match self.command {
            Some(Command::Init) => commands::init::run().await,
            Some(Command::Shard) => {
                println!("shard command not implemented yet");
                Ok(())
            }
            Some(Command::Recover) => {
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
