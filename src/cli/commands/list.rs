use std::collections::BTreeMap;

use anyhow::Result;
use colored::Colorize;

use crate::storage::config::manifest_path;
use crate::storage::manifest::Manifest;

pub async fn run(prefix: Option<String>) -> Result<()> {
    let manifest = Manifest::open(&manifest_path()?)?;
    let files = manifest.list_files()?;

    if files.is_empty() {
        println!("No backups yet. Try: keplr shard <file>");
        return Ok(());
    }

    if let Some(prefix) = prefix {
        return run_flat(&manifest, &files, &prefix);
    }

    // Group files by directory prefix. Bare filenames use "" as key.
    let mut groups: BTreeMap<String, GroupStats> = BTreeMap::new();

    for file in &files {
        let dir = dir_prefix(&file.original_name);
        let fragments = manifest.get_fragments(&file.id)?;
        let expected = manifest.expected_fragments_for_file(file)?;
        let required = manifest.required_fragments_for_file(file)?;

        let status = if fragments.len() >= expected {
            FragStatus::Complete
        } else if fragments.len() >= required {
            FragStatus::Recoverable
        } else {
            FragStatus::Degraded
        };

        let entry = groups.entry(dir.to_string()).or_insert_with(GroupStats::default);
        entry.file_count += 1;
        entry.total_size += file.file_size;
        entry.total_fragments += fragments.len();
        entry.expected_fragments += expected;
        entry.worst_status = entry.worst_status.max(status);
        if entry.latest_date < file.created_at {
            entry.latest_date = file.created_at;
        }
    }

    println!(
        "{:<30} {:>6} {:>10} {:>11} {:>10}",
        "Name", "Files", "Size", "Fragments", "Date"
    );
    println!("{}", "-".repeat(72));

    for (dir, stats) in &groups {
        let label = if dir.is_empty() {
            "(ungrouped)".to_string()
        } else {
            truncate_name(&format!("{dir}/"), 30)
        };

        let row = format!(
            "{:<30} {:>6} {:>10} {:>11} {:>10}",
            label,
            stats.file_count,
            human_size(stats.total_size),
            format!("{}/{}", stats.total_fragments, stats.expected_fragments),
            stats.latest_date.format("%Y-%m-%d"),
        );

        let row = match stats.worst_status {
            FragStatus::Complete => row.green().to_string(),
            FragStatus::Recoverable => row.yellow().to_string(),
            FragStatus::Degraded => row.red().to_string(),
        };

        println!("{row}");
    }

    Ok(())
}

fn run_flat(
    manifest: &Manifest,
    files: &[crate::models::FileEntry],
    prefix: &str,
) -> Result<()> {
    let ungrouped = prefix == "." || prefix.is_empty();

    let matched: Vec<_> = files
        .iter()
        .filter(|file| {
            if ungrouped {
                !file.original_name.contains('/')
            } else {
                let norm = prefix.trim_end_matches('/');
                let name = &file.original_name;
                name == norm
                    || name.starts_with(&format!("{norm}/"))
            }
        })
        .collect();

    if matched.is_empty() {
        println!("No files found matching '{prefix}'.");
        return Ok(());
    }

    println!(
        "{:<50} {:>10} {:>11} {:>10}  {}",
        "Name", "Size", "Fragments", "Date", "ID"
    );
    println!("{}", "-".repeat(95));

    for file in matched {
        let fragments = manifest.get_fragments(&file.id)?;
        let expected = manifest.expected_fragments_for_file(file)?;
        let required = manifest.required_fragments_for_file(file)?;

        let status = if fragments.len() >= expected {
            FragStatus::Complete
        } else if fragments.len() >= required {
            FragStatus::Recoverable
        } else {
            FragStatus::Degraded
        };

        let row = format!(
            "{:<50} {:>10} {:>11} {:>10}  {}",
            truncate_name(&file.original_name, 50),
            human_size(file.file_size),
            format!("{}/{}", fragments.len(), expected),
            file.created_at.format("%Y-%m-%d"),
            &file.id[..8],
        );

        let row = match status {
            FragStatus::Complete => row.green().to_string(),
            FragStatus::Recoverable => row.yellow().to_string(),
            FragStatus::Degraded => row.red().to_string(),
        };

        println!("{row}");
    }

    Ok(())
}

#[derive(Default)]
struct GroupStats {
    file_count: usize,
    total_size: u64,
    total_fragments: usize,
    expected_fragments: usize,
    worst_status: FragStatus,
    latest_date: chrono::DateTime<chrono::Utc>,
}

#[derive(Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum FragStatus {
    #[default]
    Complete,
    Recoverable,
    Degraded,
}

fn dir_prefix(name: &str) -> &str {
    match name.find('/') {
        Some(pos) => &name[..pos],
        None => "",
    }
}

fn truncate_name(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        return name.to_string();
    }
    let truncated: String = name.chars().take(max - 3).collect();
    format!("{truncated}...")
}

fn human_size(size: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;

    let size_f64 = size as f64;
    if size_f64 >= GB {
        format!("{:.1}GB", size_f64 / GB)
    } else if size_f64 >= MB {
        format!("{:.1}MB", size_f64 / MB)
    } else if size_f64 >= KB {
        format!("{:.1}KB", size_f64 / KB)
    } else {
        format!("{size}B")
    }
}

#[cfg(test)]
mod tests {
    use super::{dir_prefix, human_size, truncate_name};

    #[test]
    fn dir_prefix_returns_empty_for_bare_filename() {
        assert_eq!(dir_prefix("archive.tar"), "");
    }

    #[test]
    fn dir_prefix_returns_parent_path() {
        assert_eq!(dir_prefix("documents/reports/photo.png"), "documents");
    }

    #[test]
    fn truncate_name_adds_ellipsis() {
        assert_eq!(truncate_name("abcdefghijklmnopqrstuvwxyz", 8), "abcde...");
    }

    #[test]
    fn human_size_formats_gigabytes() {
        assert_eq!(human_size(2 * 1024 * 1024 * 1024), "2.0GB");
    }
}
