pub mod commands;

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

pub fn bootstrap() {}
