use anyhow::Result;
use colored::Colorize;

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
        "{:<36} {:<24} {:<10} {:<11} {:<12}",
        "File ID", "Name", "Size", "Fragments", "Created"
    );
    println!("{}", "-".repeat(100));

    for file in files {
        let fragments = manifest.get_fragments(&file.id)?;
        let fragment_display = format!("{}/{}", fragments.len(), file.total_shards);
        let row = format!(
            "{:<36} {:<24} {:<10} {:<11} {:<12}",
            file.id,
            truncate_name(&file.original_name),
            human_size(file.file_size),
            fragment_display,
            file.created_at.format("%Y-%m-%d")
        );

        if fragments.len() >= file.total_shards as usize {
            println!("{}", row.green());
        } else if fragments.len() >= file.threshold as usize {
            println!("{}", row.yellow());
        } else {
            println!("{}", row.red());
        }
    }

    Ok(())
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
    use super::{human_size, truncate_name};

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
