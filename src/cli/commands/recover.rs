use std::path::PathBuf;

use anyhow::Result;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use colored::Colorize;
use dialoguer::Confirm;
use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use tokio::io::AsyncWriteExt;
use tokio::task::JoinSet;

use crate::cli::prompts::prompt_masked_passphrase;
use crate::crypto::compression;
use crate::crypto::encryption::Cipher;
use crate::crypto::fragmentation::Fragmenter;
use crate::crypto::hashing;
use crate::crypto::key_derivation::derive_key;
use crate::error::KeplrError;
use crate::providers::load_provider;
use crate::storage::config::manifest_path_async;
use crate::storage::manifest::Manifest;

pub async fn run(file_id: String, output: Option<PathBuf>) -> Result<()> {
    let manifest_db_path = manifest_path_async().await?;
    let (file_entry, fragments) = {
        let manifest = Manifest::open(&manifest_db_path)?;
        let resolved_file_id = manifest.resolve_file_id(&file_id)?;
        let file_entry = manifest.get_file(&resolved_file_id)?;
        let fragments = manifest.get_fragments(&resolved_file_id)?;
        (file_entry, fragments)
    };

    println!("Recovering {}...", file_entry.original_name);

    let output_path = output.unwrap_or_else(|| PathBuf::from(&file_entry.original_name));
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            tokio::fs::create_dir_all(parent).await?;
        }
    }
    if tokio::fs::try_exists(&output_path).await? {
        let overwrite = Confirm::new()
            .with_prompt(format!(
                "Overwrite existing file at {}?",
                output_path.display()
            ))
            .default(false)
            .interact()?;
        if !overwrite {
            return Ok(());
        }
    }

    let passphrase = prompt_masked_passphrase("Passphrase")?;

    println!("Downloading fragments...");
    let multi_progress = MultiProgress::new();
    let progress_style = ProgressStyle::with_template(
        "{spinner:.green} {msg} [{elapsed_precise}] {bar:40.cyan/blue} {pos}/{len}",
    )
    .map_err(|err| KeplrError::Other(err.into()))?;
    let shard_style = ProgressStyle::with_template("{spinner:.green} {msg} [{elapsed_precise}]")
        .map_err(|err| KeplrError::Other(err.into()))?;
    let required_fragments = file_entry.threshold as usize;
    let chunk_groups = group_fragments_by_chunk(fragments);
    let download_progress = multi_progress.add(ProgressBar::new(
        (required_fragments * chunk_groups.len()) as u64,
    ));
    download_progress.set_style(progress_style);
    download_progress.set_message("Downloading required shards");
    download_progress.enable_steady_tick(std::time::Duration::from_millis(100));

    let fragmenter = Fragmenter::new(file_entry.threshold, file_entry.total_shards)?;
    let salt_bytes = STANDARD
        .decode(&file_entry.kdf_salt)
        .map_err(|err| KeplrError::Crypto(err.to_string()))?;
    let salt: [u8; 16] = salt_bytes
        .as_slice()
        .try_into()
        .map_err(|_| KeplrError::Crypto("invalid stored KDF salt".to_string()))?;
    let key = derive_key(&passphrase, &salt)?;
    let cipher = Cipher::new(key);
    let mut output_file = tokio::fs::File::create(&output_path).await?;
    let mut file_hasher = Sha256::new();

    for (chunk_index, chunk_fragments) in chunk_groups {
        let recovered_fragments = download_chunk_fragments(
            chunk_index,
            chunk_fragments,
            required_fragments,
            &multi_progress,
            &download_progress,
            &shard_style,
        )
        .await?;

        println!("Reconstructing chunk {}...", chunk_index + 1);
        let encrypted = fragmenter.reconstruct(&recovered_fragments)?;

        println!("Decrypting chunk {}...", chunk_index + 1);
        let decrypted = cipher
            .decrypt(&encrypted)
            .map_err(|_| KeplrError::Crypto("Wrong passphrase or corrupted data".to_string()))?;

        println!("Decompressing chunk {}...", chunk_index + 1);
        let decompressed = compression::decompress(&decrypted)?;
        file_hasher.update(&decompressed);
        output_file.write_all(&decompressed).await?;
    }

    output_file.flush().await?;
    download_progress.finish_with_message("Downloaded required shards");

    if hex::encode(file_hasher.finalize()) != file_entry.file_hash {
        return Err(KeplrError::Crypto("File integrity check failed".to_string()).into());
    }

    println!("\u{2713} Recovered to {}", output_path.display());

    Ok(())
}

fn group_fragments_by_chunk(
    fragments: Vec<crate::models::Fragment>,
) -> BTreeMap<u32, Vec<crate::models::Fragment>> {
    let mut grouped = BTreeMap::new();
    for fragment in fragments {
        grouped
            .entry(fragment.chunk_index)
            .or_insert_with(Vec::new)
            .push(fragment);
    }
    grouped
}

async fn download_chunk_fragments(
    chunk_index: u32,
    fragments: Vec<crate::models::Fragment>,
    required_fragments: usize,
    multi_progress: &MultiProgress,
    download_progress: &ProgressBar,
    shard_style: &ProgressStyle,
) -> Result<Vec<Vec<u8>>> {
    let mut download_set = JoinSet::new();
    for fragment in fragments {
        let progress = multi_progress.add(ProgressBar::new_spinner());
        progress.set_style(shard_style.clone());
        progress.set_message(format!(
            "Downloading chunk {} shard {} from {}",
            chunk_index + 1,
            fragment.fragment_index + 1,
            fragment.provider
        ));
        progress.enable_steady_tick(std::time::Duration::from_millis(100));

        download_set.spawn(async move {
            let provider = load_provider(&fragment.provider).await?;
            let bytes = provider.download(&fragment.provider_file_id).await?;
            progress.finish_with_message(format!(
                "Downloaded chunk {} shard {} from {}",
                chunk_index + 1,
                fragment.fragment_index + 1,
                fragment.provider
            ));
            Ok::<_, KeplrError>((fragment, bytes))
        });
    }

    let mut recovered_fragments = Vec::new();
    let mut reached_threshold = false;
    while let Some(result) = download_set.join_next().await {
        match result {
            Ok(Ok((fragment, bytes))) => {
                if hashing::hash(&bytes) == fragment.fragment_hash {
                    download_progress.inc(1);
                    recovered_fragments.push(bytes);
                    if recovered_fragments.len() == required_fragments {
                        reached_threshold = true;
                        download_set.abort_all();
                        break;
                    }
                } else {
                    eprintln!(
                        "{}",
                        format!(
                            "Warning: hash mismatch for chunk {} shard {} from {}",
                            chunk_index + 1,
                            fragment.fragment_index + 1,
                            fragment.provider
                        )
                        .yellow()
                    );
                }
            }
            Ok(Err(err)) => {
                eprintln!(
                    "{}",
                    format!("Warning: fragment download failed: {err}").yellow()
                );
            }
            Err(err) => {
                eprintln!(
                    "{}",
                    format!("Warning: download task failed: {err}").yellow()
                );
            }
        }
    }

    while let Some(result) = download_set.join_next().await {
        if let Ok(Err(err)) = result {
            eprintln!(
                "{}",
                format!("Warning: fragment download failed: {err}").yellow()
            );
        }
    }

    if !reached_threshold {
        return Err(KeplrError::InsufficientFragments {
            have: recovered_fragments.len(),
            need: required_fragments,
        }
        .into());
    }

    Ok(recovered_fragments)
}
