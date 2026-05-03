use anyhow::Result;
use colored::Colorize;

use crate::providers::load_provider;
use crate::storage::config::manifest_path;
use crate::storage::manifest::Manifest;

pub async fn run(file_ids: Vec<String>) -> Result<()> {
    if file_ids.is_empty() {
        eprintln!("No file IDs provided.");
        return Ok(());
    }

    let manifest = Manifest::open(&manifest_path()?)?;

    for id in file_ids {
        let file_id = match manifest.resolve_file_id(&id) {
            Ok(id) => id,
            Err(err) => {
                eprintln!("{} {id}: {err}", "error:".red());
                continue;
            }
        };
        let file = manifest.get_file(&file_id)?;

        println!("Deleting {} ({})", file.original_name, &file_id[..8]);

        let fragments = manifest.get_fragments(&file_id)?;
        let mut errors = 0usize;

        for fragment in &fragments {
            match load_provider(&fragment.provider).await {
                Ok(provider) => {
                    if let Err(err) = provider.delete(&fragment.provider_file_id).await {
                        eprintln!(
                            "  {} failed to delete fragment from {}: {err}",
                            "warn:".yellow(),
                            fragment.provider
                        );
                        errors += 1;
                    }
                }
                Err(err) => {
                    eprintln!(
                        "  {} could not load provider {}: {err}",
                        "warn:".yellow(),
                        fragment.provider
                    );
                    errors += 1;
                }
            }
        }

        if errors > 0 {
            eprintln!(
                "  {} {errors} fragment(s) could not be deleted from providers; removing from manifest anyway",
                "warn:".yellow()
            );
        }

        manifest.delete_file_metadata(&file_id)?;
        println!("  {}", "Deleted.".green());
    }

    Ok(())
}
