use anyhow::Result;
use colored::Colorize;
use std::collections::BTreeSet;

use crate::storage::config::manifest_path;
use crate::storage::manifest::Manifest;

pub async fn run() -> Result<()> {
    let manifest = Manifest::open(&manifest_path()?)?;
    let files = manifest.list_files()?;

    if files.is_empty() {
        println!("No backups yet. Try: keplr shard <file>");
        return Ok(());
    }

    println!(
        "{:<10} {:<24} {:<10} {:<11} {:<12}",
        "File ID", "Name", "Size", "Fragments", "Created"
    );
    println!("{}", "-".repeat(72));

    for file in files {
        let fragments = manifest.get_fragments(&file.id)?;
        let chunk_count = fragments
            .iter()
            .map(|fragment| fragment.chunk_index)
            .collect::<BTreeSet<_>>()
            .len()
            .max(1);
        let fragment_display = format!(
            "{}/{}",
            fragments.len(),
            chunk_count * file.total_shards as usize
        );
        let row = format!(
            "{:<10} {:<24} {:<10} {:<11} {:<12}",
            short_id(&file.id),
            truncate_name(&file.original_name),
            human_size(file.file_size),
            fragment_display,
            file.created_at.format("%Y-%m-%d")
        );

        let expected_fragments = chunk_count * file.total_shards as usize;
        if fragments.len() >= expected_fragments {
            println!("{}", row.green());
        } else if fragments.len() >= chunk_count * file.threshold as usize {
            println!("{}", row.yellow());
        } else {
            println!("{}", row.red());
        }
    }

    Ok(())
}

fn short_id(id: &str) -> &str {
    let end = usize::min(8, id.len());
    &id[..end]
}

fn truncate_name(name: &str) -> String {
    if name.chars().count() <= 24 {
        return name.to_string();
    }

    let truncated: String = name.chars().take(21).collect();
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
    use super::{human_size, short_id, truncate_name};

    #[test]
    fn short_id_returns_first_eight_chars() {
        assert_eq!(short_id("1234567890"), "12345678");
    }

    #[test]
    fn truncate_name_adds_ellipsis() {
        assert_eq!(
            truncate_name("abcdefghijklmnopqrstuvwxyz"),
            "abcdefghijklmnopqrstu..."
        );
    }

    #[test]
    fn human_size_formats_gigabytes() {
        assert_eq!(human_size(2 * 1024 * 1024 * 1024), "2.0GB");
    }
}
