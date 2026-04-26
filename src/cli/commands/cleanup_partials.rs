use anyhow::Result;
use colored::Colorize;

use crate::providers::load_provider;
use crate::storage::config::manifest_path_async;
use crate::storage::manifest::Manifest;

pub async fn run() -> Result<()> {
    let manifest_db_path = manifest_path_async().await?;
    let uploading_files = Manifest::open(&manifest_db_path)?.get_uploading_files()?;

    if uploading_files.is_empty() {
        println!("No partial uploads to clean up.");
        return Ok(());
    }

    let mut removed_files = 0usize;
    let mut removed_fragments = 0usize;
    let mut failed_deletes = 0usize;

    for file in uploading_files {
        println!(
            "Cleaning partial upload {} ({})",
            file.original_name, file.id
        );
        let fragments = Manifest::open(&manifest_db_path)?.get_fragments(&file.id)?;

        for fragment in fragments {
            let provider = load_provider(&fragment.provider).await?;
            match provider.delete(&fragment.provider_file_id).await {
                Ok(()) => {
                    Manifest::open(&manifest_db_path)?.delete_fragment(&fragment.id)?;
                    removed_fragments += 1;
                    println!(
                        "{}",
                        format!(
                            "Removed chunk {} shard {} from {}",
                            fragment.chunk_index + 1,
                            fragment.fragment_index + 1,
                            fragment.provider
                        )
                        .green()
                    );
                }
                Err(err) => {
                    failed_deletes += 1;
                    eprintln!(
                        "{}",
                        format!(
                            "Failed to remove chunk {} shard {} from {}: {}",
                            fragment.chunk_index + 1,
                            fragment.fragment_index + 1,
                            fragment.provider,
                            err
                        )
                        .yellow()
                    );
                }
            }
        }

        if Manifest::open(&manifest_db_path)?
            .get_fragments(&file.id)?
            .is_empty()
        {
            Manifest::open(&manifest_db_path)?.delete_file(&file.id)?;
            removed_files += 1;
            println!("{}", format!("Removed partial record {}", file.id).green());
        } else {
            eprintln!(
                "{}",
                format!("Partial record {} still has undeleted shards", file.id).yellow()
            );
        }
    }

    println!(
        "Cleanup complete: removed {} partial uploads and {} shards",
        removed_files, removed_fragments
    );
    if failed_deletes > 0 {
        eprintln!(
            "{}",
            format!(
                "{} shard deletions failed and were left in the manifest for retry",
                failed_deletes
            )
            .yellow()
        );
    }

    Ok(())
}
