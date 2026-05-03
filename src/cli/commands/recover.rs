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
use crate::crypto::fragmentation::{ErasureCoder, Fragmenter};
use crate::crypto::hashing;
use crate::crypto::key_derivation::derive_key;
use crate::error::KeplrError;
use crate::models::{ChunkMetadata, EncodingScheme};
use crate::providers::load_provider;
use crate::storage::config::manifest_path_async;
use crate::storage::manifest::Manifest;

pub async fn run(file_id: String, output: Option<PathBuf>) -> Result<()> {
    let manifest_db_path = manifest_path_async().await?;
    let (file_entry, fragments, chunk_metadata) = {
        let manifest = Manifest::open(&manifest_db_path)?;
        let resolved_file_id = manifest.resolve_file_id(&file_id)?;
        let file_entry = manifest.get_file(&resolved_file_id)?;
        let fragments = manifest.get_fragments(&resolved_file_id)?;
        let chunk_metadata = manifest.get_chunk_metadata(&resolved_file_id)?;
        (file_entry, fragments, chunk_metadata)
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
    let chunk_groups = group_fragments_by_chunk(fragments);
    let chunk_metadata = metadata_by_chunk(chunk_metadata);
    let required_fragments = chunk_groups
        .keys()
        .map(|chunk_index| {
            chunk_metadata
                .get(chunk_index)
                .map_or(file_entry.threshold as usize, |metadata| {
                    metadata.threshold as usize
                })
        })
        .sum::<usize>();
    let download_progress = multi_progress.add(ProgressBar::new(required_fragments as u64));
    download_progress.set_style(progress_style);
    download_progress.set_message("Downloading required shards");
    download_progress.enable_steady_tick(std::time::Duration::from_millis(100));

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
        let metadata = chunk_metadata
            .get(&chunk_index)
            .cloned()
            .unwrap_or(ChunkMetadata {
                file_id: file_entry.id.clone(),
                chunk_index,
                encoding_scheme: EncodingScheme::Shamir,
                threshold: file_entry.threshold,
                total_shards: file_entry.total_shards,
                shard_size: 0,
                encrypted_len: 0,
            });
        let recovered_fragments = download_chunk_fragments(
            chunk_index,
            chunk_fragments,
            metadata.threshold as usize,
            &multi_progress,
            &download_progress,
            &shard_style,
        )
        .await?;

        println!("Reconstructing chunk {}...", chunk_index + 1);
        let encrypted = reconstruct_chunk(&metadata, recovered_fragments)?;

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

fn metadata_by_chunk(metadata: Vec<ChunkMetadata>) -> BTreeMap<u32, ChunkMetadata> {
    metadata
        .into_iter()
        .map(|metadata| (metadata.chunk_index, metadata))
        .collect()
}

fn reconstruct_chunk(
    metadata: &ChunkMetadata,
    fragments: Vec<DownloadedFragment>,
) -> Result<Vec<u8>> {
    match metadata.encoding_scheme {
        EncodingScheme::ReedSolomon => {
            let coder =
                ErasureCoder::new(metadata.threshold as usize, metadata.total_shards as usize)?;
            let mut shards = vec![None; metadata.total_shards as usize];
            for fragment in fragments {
                let index = fragment.fragment_index as usize;
                if index < shards.len() {
                    shards[index] = Some(fragment.bytes);
                }
            }
            coder
                .reconstruct(shards, metadata.encrypted_len as usize)
                .map_err(Into::into)
        }
        EncodingScheme::Shamir => {
            let fragmenter = Fragmenter::new(metadata.threshold, metadata.total_shards)?;
            let bytes = fragments
                .into_iter()
                .map(|fragment| fragment.bytes)
                .collect::<Vec<_>>();
            fragmenter.reconstruct(&bytes).map_err(Into::into)
        }
    }
}

struct DownloadedFragment {
    fragment_index: u8,
    bytes: Vec<u8>,
}

async fn download_chunk_fragments(
    chunk_index: u32,
    fragments: Vec<crate::models::Fragment>,
    required_fragments: usize,
    multi_progress: &MultiProgress,
    download_progress: &ProgressBar,
    shard_style: &ProgressStyle,
) -> Result<Vec<DownloadedFragment>> {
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
                    recovered_fragments.push(DownloadedFragment {
                        fragment_index: fragment.fragment_index,
                        bytes,
                    });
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

#[cfg(test)]
mod tests {
    use super::{metadata_by_chunk, reconstruct_chunk, DownloadedFragment};
    use crate::crypto::fragmentation::ErasureCoder;
    use crate::models::{ChunkMetadata, EncodingScheme};

    #[test]
    fn metadata_by_chunk_handles_variable_totals() {
        let metadata = metadata_by_chunk(vec![
            ChunkMetadata {
                file_id: "file".to_string(),
                chunk_index: 0,
                encoding_scheme: EncodingScheme::ReedSolomon,
                threshold: 5,
                total_shards: 7,
                shard_size: 10,
                encrypted_len: 50,
            },
            ChunkMetadata {
                file_id: "file".to_string(),
                chunk_index: 1,
                encoding_scheme: EncodingScheme::ReedSolomon,
                threshold: 5,
                total_shards: 5,
                shard_size: 10,
                encrypted_len: 50,
            },
        ]);

        assert_eq!(metadata[&0].total_shards, 7);
        assert_eq!(metadata[&1].total_shards, 5);
    }

    #[test]
    fn reconstruct_chunk_uses_fragment_indexes_for_reed_solomon() {
        let coder = ErasureCoder::new(5, 7).unwrap();
        let encoded = coder.encode(b"recover indexed shards").unwrap();
        let fragments = encoded
            .shards
            .into_iter()
            .enumerate()
            .filter(|(index, _)| *index != 1 && *index != 4)
            .map(|(index, bytes)| DownloadedFragment {
                fragment_index: index as u8,
                bytes,
            })
            .collect::<Vec<_>>();
        let metadata = ChunkMetadata {
            file_id: "file".to_string(),
            chunk_index: 0,
            encoding_scheme: EncodingScheme::ReedSolomon,
            threshold: 5,
            total_shards: 7,
            shard_size: encoded.shard_size as u64,
            encrypted_len: encoded.original_len as u64,
        };

        let recovered = reconstruct_chunk(&metadata, fragments).unwrap();

        assert_eq!(recovered, b"recover indexed shards");
    }
}
