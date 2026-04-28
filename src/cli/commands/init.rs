use anyhow::Result;
use colored::Colorize;
use dialoguer::{theme::ColorfulTheme, Confirm, MultiSelect, Password};

use crate::providers::{authenticate_provider, provider_secret_file};
use crate::storage::config::{
    config_dir_async, config_file_path_async, manifest_path_async, Config, FIXED_PROVIDER_CATALOG,
};
use crate::storage::manifest::Manifest;
use crate::storage::secrets::{delete_secret_async, secret_file_path_async};

pub async fn run() -> Result<()> {
    let config_path = config_file_path_async().await?;
    let mut existing_config = Config::load_async(&config_path).await?;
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
    println!("Space toggles providers. Enter confirms the selection.");

    let connected_providers = detect_connected_providers().await?;
    let selected_providers = prompt_for_provider_selection(&connected_providers)?;

    for provider in FIXED_PROVIDER_CATALOG {
        let provider_name = (*provider).to_string();
        let was_connected = connected_providers.contains(&provider_name);
        let should_be_connected = selected_providers.contains(&provider_name);

        match (was_connected, should_be_connected) {
            (true, false) => {
                disconnect_provider(provider).await?;
                println!("{}", format!("\u{2713} {provider} disconnected").yellow());
            }
            (false, true) => {
                println!("Authenticating with {provider}...");
                match authenticate_provider(provider).await {
                    Ok(()) => {
                        println!("{}", format!("\u{2713} {provider} authenticated").green());
                    }
                    Err(err) => {
                        println!("{} {}", "x".red(), err);
                        return Err(err.into());
                    }
                }
            }
            _ => {}
        }
    }

    let authenticated_providers = detect_connected_providers().await?;

    let passphrase = prompt_for_passphrase()?;
    println!(
        "Passphrase strength: {}",
        passphrase_strength(&passphrase).yellow()
    );

    existing_config.providers = authenticated_providers.clone();
    existing_config.save_async(&config_path).await?;

    let manifest_path = manifest_path_async().await?;
    Manifest::open(&manifest_path)?;

    println!();
    println!("{}", "Setup complete".green());
    println!(
        "Providers configured: {}",
        format_provider_summary(&authenticated_providers)
    );
    println!(
        "Default sharding: {}-of-{}",
        existing_config.default_threshold, existing_config.default_total_shards
    );
    println!("Config location: {}", config_dir_async().await?.display());
    if authenticated_providers.len() < FIXED_PROVIDER_CATALOG.len() {
        println!(
            "{}",
            format!(
                "Sharding still requires all 8 providers. Connected: {}/8.",
                authenticated_providers.len()
            )
            .yellow()
        );
    }
    println!();
    println!("Try: keplr shard <yourfile>");

    Ok(())
}

async fn detect_connected_providers() -> Result<Vec<String>> {
    let mut connected = Vec::new();

    for provider in FIXED_PROVIDER_CATALOG {
        let secret_file = provider_secret_file(provider)?;
        let secret_path = secret_file_path_async(secret_file).await?;
        if tokio::fs::try_exists(&secret_path).await? {
            connected.push(provider.to_string());
        }
    }

    Ok(connected)
}

fn prompt_for_provider_selection(connected_providers: &[String]) -> Result<Vec<String>> {
    let items = FIXED_PROVIDER_CATALOG
        .iter()
        .map(|provider| {
            provider_label(
                provider,
                connected_providers.contains(&provider.to_string()),
            )
        })
        .collect::<Vec<_>>();
    let defaults = FIXED_PROVIDER_CATALOG
        .iter()
        .map(|provider| connected_providers.contains(&provider.to_string()))
        .collect::<Vec<_>>();

    let selected_indexes = MultiSelect::with_theme(&ColorfulTheme::default())
        .with_prompt("Select providers to keep connected")
        .items(&items)
        .defaults(&defaults)
        .interact()?;

    Ok(selected_indexes
        .into_iter()
        .map(|index| FIXED_PROVIDER_CATALOG[index].to_string())
        .collect())
}

fn provider_label(provider: &str, connected: bool) -> String {
    if connected {
        format!("{provider} (connected)")
    } else {
        format!("{provider} (not connected)")
    }
}

async fn disconnect_provider(provider: &str) -> Result<()> {
    let secret_file = provider_secret_file(provider)?;
    delete_secret_async(secret_file).await?;
    Ok(())
}

fn format_provider_summary(providers: &[String]) -> String {
    if providers.is_empty() {
        "none".to_string()
    } else {
        providers.join(", ")
    }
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
    use super::{format_provider_summary, passphrase_strength, provider_label};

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

    #[test]
    fn provider_label_marks_connected_provider() {
        assert_eq!(
            provider_label("google_drive", true),
            "google_drive (connected)"
        );
        assert_eq!(provider_label("mega", false), "mega (not connected)");
    }

    #[test]
    fn empty_provider_summary_is_none() {
        assert_eq!(format_provider_summary(&[]), "none");
    }
}
