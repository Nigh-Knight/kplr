use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::Result;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use dialoguer::Password;
use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use sharks::Sharks;
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::crypto::compression;
use crate::crypto::encryption::Cipher;
use crate::crypto::fragmentation::Fragmenter;
use crate::crypto::hashing;
use crate::crypto::key_derivation::{derive_key, generate_salt};
use crate::error::KeplrError;
use crate::models::{FileEntry, FileStatus, Fragment};
use crate::providers::load_provider;
use crate::storage::config::{config_file_path_async, manifest_path_async, Config};
use crate::storage::manifest::Manifest;

pub async fn run(file_path: PathBuf, threshold: u8, total_shards: u8) -> Result<()> {
    let total_start = Instant::now();
    verify_input_file(&file_path).await?;

    let metadata = tokio::fs::metadata(&file_path).await?;
    let file_size = metadata.len();
    let max_file_size = Config::default().max_file_size;
    if file_size > max_file_size {
        return Err(KeplrError::FileTooLarge {
            size: file_size,
            max: max_file_size,
        }
        .into());
    }

    let file_name = file_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| KeplrError::Config("invalid file name".to_string()))?
        .to_string();

    println!("Reading {file_name} ({file_size} bytes)...");
    let read_start = Instant::now();
    let file_bytes = tokio::fs::read(&file_path).await?;
    println!("Read complete in {}", format_duration(read_start.elapsed()));
    let file_hash = hashing::hash(&file_bytes);

    println!("Compressing...");
    let compress_start = Instant::now();
    let compressed = compression::compress(&file_bytes)?;
    let compression_ratio = if file_bytes.is_empty() {
        100.0
    } else {
        (compressed.len() as f64 / file_bytes.len() as f64) * 100.0
    };
    println!(
        "Compression ratio: {:.2}% ({})",
        compression_ratio,
        format_duration(compress_start.elapsed())
    );
    drop(file_bytes);

    let passphrase = Password::new().with_prompt("Passphrase").interact()?;
    let salt = generate_salt();
    let salt_b64 = STANDARD.encode(salt);

    println!("Deriving key...");
    let derive_start = Instant::now();
    let key = derive_key(&passphrase, &salt)?;
    println!("Key derived in {}", format_duration(derive_start.elapsed()));

    println!("Encrypting...");
    let encrypt_start = Instant::now();
    let encrypted = Cipher::new(key).encrypt(&compressed)?;
    println!(
        "Encryption complete in {}",
        format_duration(encrypt_start.elapsed())
    );
    drop(compressed);

    println!("Fragmenting...");
    let fragment_start = Instant::now();
    Fragmenter::new(threshold, total_shards)?;
    println!(
        "Fragmentation setup complete in {}",
        format_duration(fragment_start.elapsed())
    );

    let config = Config::load_async(&config_file_path_async().await?).await?;
    if config.providers.len() < total_shards as usize {
        return Err(KeplrError::Config(format!(
            "not enough configured providers: have {}, need {}",
            config.providers.len(),
            total_shards
        ))
        .into());
    }

    let file_entry = FileEntry::new(
        file_name.clone(),
        file_size,
        file_hash,
        threshold,
        total_shards,
        salt_b64,
        FileStatus::Uploading,
    );
    let active_providers = config.providers[..total_shards as usize].to_vec();
    let manifest_db_path = manifest_path_async().await?;
    Manifest::open(&manifest_db_path)?.add_file(&file_entry)?;

    let multi_progress = MultiProgress::new();
    let upload_style = ProgressStyle::with_template(
        "{spinner:.green} {msg} [{elapsed_precise}] {bar:40.cyan/blue} {pos}/{len}",
    )
    .map_err(|err| KeplrError::Other(err.into()))?;
    let shard_style = ProgressStyle::with_template(
        "{spinner:.green} {msg} [{elapsed_precise}] {wide_bar:.cyan/blue} {percent:>3}%",
    )
    .map_err(|err| KeplrError::Other(err.into()))?;
    let upload_progress = multi_progress.add(ProgressBar::new(total_shards as u64));
    upload_progress.set_style(upload_style);
    upload_progress.set_message("Uploading shards");
    upload_progress.enable_steady_tick(Duration::from_millis(100));

    let file_id = file_entry.id.clone();
    let upload_start = Instant::now();
    let mut upload_set = JoinSet::new();
    let sharks = Sharks(threshold);
    for ((provider_name, share), fragment_index) in active_providers
        .into_iter()
        .zip(sharks.dealer(&encrypted).take(total_shards as usize))
        .zip(0..total_shards)
    {
        let fragment_bytes = Vec::from(&share);
        let upload_file_name = file_name.clone();
        let upload_file_id = file_id.clone();
        let progress = multi_progress.add(ProgressBar::new(fragment_bytes.len() as u64));
        progress.set_style(shard_style.clone());
        progress.set_message(format!(
            "Uploading shard {} to {}",
            fragment_index + 1,
            provider_name
        ));
        progress.enable_steady_tick(Duration::from_millis(100));
        let progress_for_updates = progress.clone();
        let (progress_tx, mut progress_rx) = mpsc::unbounded_channel();

        upload_set.spawn(async move {
            let progress_task = tokio::spawn(async move {
                while let Some(uploaded_bytes) = progress_rx.recv().await {
                    progress_for_updates.set_position(uploaded_bytes);
                }
            });
            let provider = load_provider(&provider_name).await?;
            let provider_file_id = provider
                .upload(
                    &format!("{upload_file_name}.part{fragment_index}"),
                    &fragment_bytes,
                    Some(progress_tx),
                )
                .await?;
            progress_task
                .await
                .map_err(|err| KeplrError::Other(anyhow::Error::new(err)))?;
            progress.finish_with_message(format!(
                "Uploaded shard {} to {}",
                fragment_index + 1,
                provider_name
            ));

            Ok::<_, KeplrError>(Fragment {
                id: uuid::Uuid::new_v4().to_string(),
                file_id: upload_file_id,
                fragment_index,
                provider: provider_name,
                provider_file_id,
                fragment_size: fragment_bytes.len() as u64,
                fragment_hash: hashing::hash(&fragment_bytes),
            })
        });
    }

    let mut uploaded_fragments = Vec::new();
    while let Some(result) = upload_set.join_next().await {
        match result {
            Ok(Ok(fragment)) => {
                upload_progress.inc(1);
                Manifest::open(&manifest_db_path)?.add_fragment(&fragment)?;
                uploaded_fragments.push(fragment);
            }
            Ok(Err(err)) => {
                upload_progress.abandon_with_message("Upload failed");
                eprintln!("Upload failed: {err}");
                eprintln!(
                    "Cleanup of already-uploaded fragments is not available in the current provider interface."
                );
                return Err(err.into());
            }
            Err(err) => {
                upload_progress.abandon_with_message("Upload failed");
                return Err(KeplrError::Other(anyhow::Error::new(err)).into());
            }
        }
    }

    uploaded_fragments.sort_by_key(|fragment| fragment.fragment_index);
    upload_progress.finish_with_message("Uploaded all shards");
    println!(
        "Uploaded {} shards in {}",
        uploaded_fragments.len(),
        format_duration(upload_start.elapsed())
    );

    let persist_start = Instant::now();
    Manifest::open(&manifest_db_path)?.update_file_status(&file_entry.id, FileStatus::Active)?;
    println!(
        "Manifest updated in {}",
        format_duration(persist_start.elapsed())
    );

    println!();
    println!("File ID: {}", file_entry.id);
    for fragment in &uploaded_fragments {
        println!(
            "{} -> {} ({})",
            fragment.provider, fragment.provider_file_id, fragment.fragment_hash
        );
    }
    println!("To recover: keplr recover {}", file_entry.id);
    println!("Total time: {}", format_duration(total_start.elapsed()));

    Ok(())
}

async fn verify_input_file(file_path: &Path) -> Result<()> {
    let metadata = tokio::fs::metadata(file_path)
        .await
        .map_err(KeplrError::File)?;
    if !metadata.is_file() {
        return Err(KeplrError::File(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "path is not a file",
        ))
        .into());
    }
    Ok(())
}

fn format_duration(duration: Duration) -> String {
    if duration.as_secs() >= 60 {
        format!("{:.1}m", duration.as_secs_f64() / 60.0)
    } else if duration.as_secs_f64() >= 1.0 {
        format!("{:.1}s", duration.as_secs_f64())
    } else {
        format!("{}ms", duration.as_millis())
    }
}
