use anyhow::Result;
use colored::Colorize;
use dialoguer::{theme::ColorfulTheme, MultiSelect, Password};
use indicatif::{ProgressBar, ProgressStyle};

use crate::providers::{authenticate_provider, load_provider, provider_secret_file};
use crate::storage::config::{
    config_dir_async, config_file_path_async, manifest_path_async, Config, FIXED_PROVIDER_CATALOG,
};
use crate::storage::manifest::Manifest;
use crate::storage::secrets::{delete_secret_async, secret_file_path_async};

pub async fn run() -> Result<()> {
    let config_path = config_file_path_async().await?;
    let mut existing_config = Config::load_async(&config_path).await?;

    println!("Welcome to keplr.");
    println!("This will configure your backup providers and local manifest.");
    println!("Space toggles providers. Enter confirms the selection.");

    let provider_states = detect_provider_states().await?;
    let selected_providers = prompt_for_provider_selection(&provider_states)?;

    for provider in FIXED_PROVIDER_CATALOG {
        let provider_name = (*provider).to_string();
        let was_connected = provider_states
            .iter()
            .find(|state| state.name == provider_name)
            .map(ProviderState::is_saved)
            .unwrap_or(false);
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

    let authenticated_providers = detect_provider_states()
        .await?
        .into_iter()
        .filter(ProviderState::is_saved)
        .map(|state| state.name)
        .collect::<Vec<_>>();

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
                "Sharding still requires all {} providers. Connected: {}/{}.",
                FIXED_PROVIDER_CATALOG.len(),
                authenticated_providers.len(),
                FIXED_PROVIDER_CATALOG.len()
            )
            .yellow()
        );
    }
    println!();
    println!("Try: keplr shard <yourfile>");

    Ok(())
}

async fn detect_provider_states() -> Result<Vec<ProviderState>> {
    let mut states = Vec::new();
    let progress = ProgressBar::new_spinner();
    progress.set_style(
        ProgressStyle::with_template("{spinner:.green} {msg}").map_err(anyhow::Error::from)?,
    );
    progress.enable_steady_tick(std::time::Duration::from_millis(100));

    for provider in FIXED_PROVIDER_CATALOG {
        progress.set_message(format!("Testing {provider} connection"));
        let secret_file = provider_secret_file(provider)?;
        let secret_path = secret_file_path_async(secret_file).await?;
        if tokio::fs::try_exists(&secret_path).await? {
            let connected = match load_provider(provider).await {
                Ok(client) => client.ping().await.unwrap_or(false),
                Err(_) => false,
            };
            states.push(ProviderState::saved(provider.to_string(), connected));
        } else {
            states.push(ProviderState::missing(provider.to_string()));
        }
    }

    progress.finish_and_clear();
    Ok(states)
}

fn prompt_for_provider_selection(provider_states: &[ProviderState]) -> Result<Vec<String>> {
    let items = provider_states
        .iter()
        .map(provider_label)
        .collect::<Vec<_>>();
    let defaults = provider_states
        .iter()
        .map(ProviderState::is_saved)
        .collect::<Vec<_>>();

    let selected_indexes = MultiSelect::with_theme(&ColorfulTheme::default())
        .with_prompt("Select providers to keep connected")
        .items(&items)
        .defaults(&defaults)
        .interact()?;

    Ok(selected_indexes
        .into_iter()
        .map(|index| provider_states[index].name.clone())
        .collect())
}

fn provider_label(state: &ProviderState) -> String {
    match (state.saved, state.connected) {
        (true, true) => format!("{} (connected)", state.name),
        (true, false) => format!("{} (configured)", state.name),
        (false, _) => format!("{} (not connected)", state.name),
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
            .report(false)
            .with_prompt("Master passphrase")
            .with_confirmation("Confirm master passphrase", "Passphrases do not match.")
            .interact()?;

        if passphrase.len() < 12 {
            println!("{}", "Passphrase must be at least 12 characters.".red());
            continue;
        }

        println!("Master passphrase: {}", "*".repeat(passphrase.len()));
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProviderState {
    name: String,
    saved: bool,
    connected: bool,
}

impl ProviderState {
    fn saved(name: String, connected: bool) -> Self {
        Self {
            name,
            saved: true,
            connected,
        }
    }

    fn missing(name: String) -> Self {
        Self {
            name,
            saved: false,
            connected: false,
        }
    }

    fn is_saved(&self) -> bool {
        self.saved
    }
}

#[cfg(test)]
mod tests {
    use super::{format_provider_summary, passphrase_strength, provider_label, ProviderState};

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
            provider_label(&ProviderState::saved("google_drive".to_string(), true)),
            "google_drive (connected)"
        );
    }

    #[test]
    fn provider_label_marks_saved_but_unreachable_provider() {
        assert_eq!(
            provider_label(&ProviderState::saved("mega".to_string(), false)),
            "mega (configured)"
        );
    }

    #[test]
    fn provider_label_marks_missing_provider() {
        assert_eq!(
            provider_label(&ProviderState::missing("mega".to_string())),
            "mega (not connected)"
        );
    }

    #[test]
    fn empty_provider_summary_is_none() {
        assert_eq!(format_provider_summary(&[]), "none");
    }
}
