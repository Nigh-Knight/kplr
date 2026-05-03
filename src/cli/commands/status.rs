use anyhow::Result;
use colored::Colorize;
use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use tokio::task::JoinSet;

use crate::providers::load_provider;
use crate::storage::config::{config_file_path_async, manifest_path_async, Config};
use crate::storage::manifest::Manifest;

pub async fn run() -> Result<()> {
    let config = Config::load_async(&config_file_path_async().await?).await?;
    let multi_progress = MultiProgress::new();
    let spinner_style =
        ProgressStyle::with_template("{spinner:.green} {msg}").map_err(anyhow::Error::from)?;

    let mut check_set = JoinSet::new();
    for provider_name in config.providers {
        let progress = multi_progress.add(ProgressBar::new_spinner());
        progress.set_style(spinner_style.clone());
        progress.set_message(format!("Checking {provider_name}"));
        progress.enable_steady_tick(std::time::Duration::from_millis(100));

        check_set.spawn(async move {
            let fragment_count = Manifest::open(&manifest_path_async().await?)?
                .count_fragments_for_provider(&provider_name)?;

            match load_provider(&provider_name).await {
                Ok(provider) => {
                    let (online, note) = match provider.ping().await {
                        Ok(online) => (online, None),
                        Err(err) => (false, Some(err.to_string())),
                    };
                    let (quota, note) = if online {
                        match provider.quota().await {
                            Ok(quota) => (Some(quota), note),
                            Err(err) => (None, Some(err.to_string())),
                        }
                    } else {
                        (None, note)
                    };
                    progress.finish_with_message(format!("Checked {provider_name}"));
                    Ok::<_, anyhow::Error>(StatusRow {
                        provider: provider_name,
                        online,
                        used_bytes: quota.as_ref().map(|value| value.used_bytes),
                        total_bytes: quota.as_ref().map(|value| value.total_bytes),
                        fragment_count,
                        note,
                    })
                }
                Err(err) => {
                    progress.finish_with_message(format!("Checked {provider_name}"));
                    Ok(StatusRow {
                        provider: provider_name,
                        online: false,
                        used_bytes: None,
                        total_bytes: None,
                        fragment_count,
                        note: Some(err.to_string()),
                    })
                }
            }
        });
    }

    let mut rows = Vec::new();
    while let Some(result) = check_set.join_next().await {
        rows.push(result??);
    }
    rows.sort_by(|left, right| left.provider.cmp(&right.provider));

    println!(
        "{:<14} {:<6} {:>10} {:>10} {:>10} Notes",
        "Provider", "Status", "Used", "Capacity", "Fragments"
    );
    println!("{}", "-".repeat(96));

    let mut has_down_provider = false;
    let mut high_capacity = Vec::new();
    for row in &rows {
        let status = if row.online {
            format!("{:<6}", "OK").green().to_string()
        } else {
            has_down_provider = true;
            format!("{:<6}", "Down").red().to_string()
        };

        let used = row
            .used_bytes
            .map(human_size)
            .unwrap_or_else(|| "-".to_string());
        let capacity = row
            .total_bytes
            .map(human_size)
            .unwrap_or_else(|| "-".to_string());

        if let (Some(used_bytes), Some(total_bytes)) = (row.used_bytes, row.total_bytes) {
            if total_bytes > 0 && (used_bytes as f64 / total_bytes as f64) > 0.8 {
                high_capacity.push(row.provider.clone());
            }
        }

        println!(
            "{:<14} {} {:>10} {:>10} {:>10} {}",
            row.provider,
            status,
            used,
            capacity,
            row.fragment_count,
            row.note.as_deref().unwrap_or("-")
        );
    }

    if !high_capacity.is_empty() {
        println!(
            "{}",
            format!(
                "Warning: provider capacity above 80%: {}",
                high_capacity.join(", ")
            )
            .yellow()
        );
    }

    if has_down_provider {
        println!(
            "{}",
            "Warning: one or more providers are down. Run: keplr init to re-authenticate".red()
        );
    }

    Ok(())
}

#[derive(Debug)]
struct StatusRow {
    provider: String,
    online: bool,
    used_bytes: Option<u64>,
    total_bytes: Option<u64>,
    fragment_count: u64,
    note: Option<String>,
}

fn human_size(size: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];

    let mut value = size as f64;
    let mut unit_index = 0;
    while value >= 1024.0 && unit_index < UNITS.len() - 1 {
        value /= 1024.0;
        unit_index += 1;
    }

    if unit_index == 0 {
        format!("{size} {}", UNITS[unit_index])
    } else {
        format!("{value:.1} {}", UNITS[unit_index])
    }
}
