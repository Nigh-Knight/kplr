use anyhow::Result;
use colored::Colorize;
use console::Term;
use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use tokio::task::JoinSet;

use crate::providers::load_provider;
use crate::storage::config::{config_file_path_async, manifest_path_async, Config};
use crate::storage::manifest::Manifest;

pub async fn run() -> Result<()> {
    let config = Config::load_async(&config_file_path_async().await?).await?;
    let write_threshold = config.default_threshold as usize;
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

    let (_, terminal_width) = Term::stdout().size();
    let layout = StatusLayout::new(terminal_width as usize, &rows);
    layout.print_header();

    let mut has_down_provider = false;
    let mut usable_providers = 0usize;
    let mut total_used_bytes = 0u64;
    let mut total_available_bytes = 0u64;
    for row in &rows {
        if !row.online {
            has_down_provider = true;
        };

        let used = row
            .used_bytes
            .map(human_size)
            .unwrap_or_else(|| "-".to_string());
        let capacity = row
            .total_bytes
            .map(human_size)
            .unwrap_or_else(|| "-".to_string());
        let available = row
            .available_bytes()
            .map(human_size)
            .unwrap_or_else(|| "-".to_string());

        if row.is_usable_for_sharding() {
            usable_providers += 1;
        }

        if let Some(bytes) = row.used_bytes {
            if row.online {
                total_used_bytes = total_used_bytes.saturating_add(bytes);
            }
        }

        if let Some(bytes) = row.available_bytes() {
            total_available_bytes = total_available_bytes.saturating_add(bytes);
        }

        layout.print_row(row, &used, &capacity, &available);
    }

    if total_used_bytes > 0 {
        println!(
            "Reported used:      {} across provider(s) with quota data",
            human_size(total_used_bytes)
        );
    }

    if total_available_bytes > 0 {
        println!(
            "Reported available: {} across provider(s) with quota data",
            human_size(total_available_bytes)
        );
    }

    if usable_providers < write_threshold {
        println!(
            "{}",
            format!(
                "Warning: only {usable_providers} usable provider(s); sharding requires {write_threshold}."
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

impl StatusRow {
    fn available_bytes(&self) -> Option<u64> {
        match (self.online, self.used_bytes, self.total_bytes) {
            (true, Some(used), Some(total)) => Some(total.saturating_sub(used)),
            _ => None,
        }
    }

    fn has_free_space(&self) -> bool {
        matches!(self.available_bytes(), Some(available) if available > 0)
    }

    fn is_usable_for_sharding(&self) -> bool {
        self.online && (self.has_free_space() || self.available_bytes().is_none())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StatusLayoutKind {
    Wide,
    Medium,
    Stacked,
}

#[derive(Debug, Clone, Copy)]
struct StatusLayout {
    width: usize,
    provider_width: usize,
    note_width: usize,
    kind: StatusLayoutKind,
}

impl StatusLayout {
    fn new(terminal_width: usize, rows: &[StatusRow]) -> Self {
        let width = terminal_width.max(48);
        let provider_width = rows
            .iter()
            .map(|row| row.provider.chars().count())
            .max()
            .unwrap_or("Provider".len())
            .clamp(8, 16);

        if width >= 88 {
            let fixed_width = provider_width + 6 + 10 + 10 + 10 + 9 + 6;
            return Self {
                width,
                provider_width,
                note_width: width.saturating_sub(fixed_width).max(8),
                kind: StatusLayoutKind::Wide,
            };
        }

        if width >= 68 {
            let fixed_width = provider_width + 6 + 21 + 7 + 4;
            return Self {
                width,
                provider_width,
                note_width: width.saturating_sub(fixed_width).max(8),
                kind: StatusLayoutKind::Medium,
            };
        }

        Self {
            width,
            provider_width,
            note_width: width.saturating_sub(8).max(8),
            kind: StatusLayoutKind::Stacked,
        }
    }

    fn print_header(&self) {
        match self.kind {
            StatusLayoutKind::Wide => {
                println!(
                    "{:<provider_width$} {:<6} {:>10} {:>10} {:>10} {:>9} Notes",
                    "Provider",
                    "Status",
                    "Used",
                    "Capacity",
                    "Available",
                    "Fragments",
                    provider_width = self.provider_width
                );
            }
            StatusLayoutKind::Medium => {
                println!(
                    "{:<provider_width$} {:<6} {:>21} {:>7} Notes",
                    "Provider",
                    "Status",
                    "Storage",
                    "Frags",
                    provider_width = self.provider_width
                );
            }
            StatusLayoutKind::Stacked => {
                println!("Provider status");
            }
        }
        println!("{}", "-".repeat(self.width));
    }

    fn print_row(&self, row: &StatusRow, used: &str, capacity: &str, available: &str) {
        let status_text = if row.online { "OK" } else { "Down" };
        let status_cell = format!("{status_text:<6}");
        let status = if row.online {
            status_cell.green().to_string()
        } else {
            status_cell.red().to_string()
        };
        let provider = truncate_text(&row.provider, self.provider_width);
        let note = truncate_text(row.note.as_deref().unwrap_or("-"), self.note_width);

        match self.kind {
            StatusLayoutKind::Wide => {
                println!(
                    "{:<provider_width$} {} {:>10} {:>10} {:>10} {:>9} {}",
                    provider,
                    status,
                    used,
                    capacity,
                    available,
                    row.fragment_count,
                    note,
                    provider_width = self.provider_width
                );
            }
            StatusLayoutKind::Medium => {
                let storage = truncate_text(&format!("{used}/{capacity} ({available} free)"), 21);
                println!(
                    "{:<provider_width$} {} {:>21} {:>7} {}",
                    provider,
                    status,
                    storage,
                    row.fragment_count,
                    note,
                    provider_width = self.provider_width
                );
            }
            StatusLayoutKind::Stacked => {
                let summary_width = self.width.saturating_sub(18).max(12);
                let storage = truncate_text(
                    &format!("{used}/{capacity} ({available} free)"),
                    summary_width,
                );
                println!("{} {}", provider.bold(), status);
                println!("  storage: {storage}");
                println!("  fragments: {}", row.fragment_count);
                if note != "-" {
                    println!("  note: {note}");
                }
            }
        }
    }
}

fn truncate_text(value: &str, max_width: usize) -> String {
    let char_count = value.chars().count();
    if char_count <= max_width {
        return value.to_string();
    }

    if max_width <= 3 {
        return ".".repeat(max_width);
    }

    let prefix = value.chars().take(max_width - 3).collect::<String>();
    format!("{prefix}...")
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

#[cfg(test)]
mod tests {
    use super::{truncate_text, StatusLayout, StatusLayoutKind, StatusRow};

    fn rows() -> Vec<StatusRow> {
        vec![StatusRow {
            provider: "google_drive".to_string(),
            online: true,
            used_bytes: Some(1),
            total_bytes: Some(2),
            fragment_count: 3,
            note: Some("a long provider diagnostic message".to_string()),
        }]
    }

    #[test]
    fn layout_uses_wide_table_for_large_terminals() {
        assert_eq!(StatusLayout::new(120, &rows()).kind, StatusLayoutKind::Wide);
    }

    #[test]
    fn layout_uses_medium_table_for_mid_size_terminals() {
        assert_eq!(
            StatusLayout::new(72, &rows()).kind,
            StatusLayoutKind::Medium
        );
    }

    #[test]
    fn layout_uses_stacked_output_for_narrow_terminals() {
        assert_eq!(
            StatusLayout::new(50, &rows()).kind,
            StatusLayoutKind::Stacked
        );
    }

    #[test]
    fn truncate_text_keeps_width_bound() {
        assert_eq!(truncate_text("abcdefghijklmnopqrstuvwxyz", 8), "abcde...");
    }

    #[test]
    fn row_has_free_space_only_when_online_with_remaining_capacity() {
        let mut row = rows().remove(0);
        assert!(row.has_free_space());
        assert_eq!(row.available_bytes(), Some(1));
        assert!(row.is_usable_for_sharding());

        row.used_bytes = Some(2);
        row.total_bytes = Some(2);
        assert!(!row.has_free_space());
        assert_eq!(row.available_bytes(), Some(0));
        assert!(!row.is_usable_for_sharding());

        row.used_bytes = None;
        row.total_bytes = None;
        assert!(!row.has_free_space());
        assert_eq!(row.available_bytes(), None);
        assert!(row.is_usable_for_sharding());

        row.online = false;
        assert!(!row.is_usable_for_sharding());
    }
}
