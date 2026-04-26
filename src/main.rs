use clap::Parser;

use keplr::cli::Cli;

#[tokio::main]
async fn main() {
    let _cli = Cli::parse();
    println!("keplr bootstrap");
}
