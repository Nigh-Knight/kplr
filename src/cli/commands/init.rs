use anyhow::Result;
use colored::Colorize;
use dialoguer::{Confirm, Password};

use crate::providers::dropbox::DropboxProvider;
use crate::providers::google_drive::GoogleDriveProvider;
use crate::providers::onedrive::OneDriveProvider;
use crate::storage::config::{
    config_dir_async, config_file_path_async, manifest_path_async, Config,
};
use crate::storage::manifest::Manifest;

pub async fn run() -> Result<()> {
    let config_path = config_file_path_async().await?;
    if tokio::fs::try_exists(&config_path).await? {
        let reinitialize = Confirm::new()
            .with_prompt("Reinitialize? This will not delete existing backups.")
            .default(false)
            .interact()?;
        if !reinitialize {
            println!("Initialization cancelled.");
            return Ok(());
        }
    }

    println!("Welcome to keplr.");
    println!("This will configure your backup providers and local manifest.");

    let mut authenticated_providers = Vec::new();

    println!("Authenticating with google_drive...");
    match GoogleDriveProvider::authenticate().await {
        Ok(_) => {
            println!("{}", "\u{2713} google_drive authenticated".green());
            authenticated_providers.push("google_drive".to_string());
        }
        Err(err) => {
            println!("{} {}", "x".red(), err);
            if !Confirm::new()
                .with_prompt("Skip this provider?")
                .default(false)
                .interact()?
            {
                return Err(err.into());
            }
        }
    }

    println!("Authenticating with dropbox...");
    match DropboxProvider::authenticate().await {
        Ok(_) => {
            println!("{}", "\u{2713} dropbox authenticated".green());
            authenticated_providers.push("dropbox".to_string());
        }
        Err(err) => {
            println!("{} {}", "x".red(), err);
            if !Confirm::new()
                .with_prompt("Skip this provider?")
                .default(false)
                .interact()?
            {
                return Err(err.into());
            }
        }
    }

    println!("Authenticating with onedrive...");
    match OneDriveProvider::authenticate().await {
        Ok(_) => {
            println!("{}", "\u{2713} onedrive authenticated".green());
            authenticated_providers.push("onedrive".to_string());
        }
        Err(err) => {
            println!("{} {}", "x".red(), err);
            if !Confirm::new()
                .with_prompt("Skip this provider?")
                .default(false)
                .interact()?
            {
                return Err(err.into());
            }
        }
    }

    let passphrase = prompt_for_passphrase()?;
    println!(
        "Passphrase strength: {}",
        passphrase_strength(&passphrase).yellow()
    );

    let config = Config {
        providers: authenticated_providers,
        ..Config::default()
    };
    config.save_async(&config_path).await?;

    let manifest_path = manifest_path_async().await?;
    Manifest::open(&manifest_path)?;

    println!();
    println!("{}", "Setup complete".green());
    println!("Providers configured: {}", config.providers.join(", "));
    println!(
        "Default sharding: {}-of-{}",
        config.default_threshold, config.default_total_shards
    );
    println!("Config location: {}", config_dir_async().await?.display());
    println!();
    println!("Try: keplr shard <yourfile>");

    Ok(())
}

fn prompt_for_passphrase() -> Result<String> {
    loop {
        let passphrase = Password::new()
            .with_prompt("Master passphrase")
            .with_confirmation("Confirm master passphrase", "Passphrases do not match.")
            .interact()?;

        if passphrase.len() < 12 {
            println!("{}", "Passphrase must be at least 12 characters.".red());
            continue;
        }

        return Ok(passphrase);
    }
}

fn passphrase_strength(passphrase: &str) -> &'static str {
    let mut score = 0;

    if passphrase.len() >= 16 {
        score += 1;
    }
    if passphrase.chars().any(|ch| ch.is_ascii_lowercase()) {
        score += 1;
    }
    if passphrase.chars().any(|ch| ch.is_ascii_uppercase()) {
        score += 1;
    }
    if passphrase.chars().any(|ch| ch.is_ascii_digit()) {
        score += 1;
    }
    if passphrase.chars().any(|ch| !ch.is_ascii_alphanumeric()) {
        score += 1;
    }

    match score {
        0..=2 => "weak",
        3..=4 => "medium",
        _ => "strong",
    }
}

#[cfg(test)]
mod tests {
    use super::passphrase_strength;

    #[test]
    fn short_simple_passphrase_is_weak() {
        assert_eq!(passphrase_strength("abcdefghijkl"), "weak");
    }

    #[test]
    fn mixed_passphrase_is_medium() {
        assert_eq!(passphrase_strength("Abcdefghijk1"), "medium");
    }

    #[test]
    fn long_complex_passphrase_is_strong() {
        assert_eq!(passphrase_strength("Abcdefghijk1!mnop"), "strong");
    }
}
