use std::path::{Path, PathBuf};

use anyhow::Result;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use dialoguer::Password;
use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use tokio::task::JoinSet;

use crate::crypto::compression;
use crate::crypto::encryption::Cipher;
use crate::crypto::fragmentation::Fragmenter;
use crate::crypto::hashing;
use crate::crypto::key_derivation::{derive_key, generate_salt};
use crate::error::KeplrError;
use crate::models::{FileEntry, FileStatus, Fragment};
use crate::providers::dropbox::DropboxProvider;
use crate::providers::google_drive::GoogleDriveProvider;
use crate::providers::onedrive::OneDriveProvider;
use crate::providers::CloudProvider;
use crate::storage::config::{config_file_path, manifest_path, Config};
use crate::storage::manifest::Manifest;

pub async fn run(file_path: PathBuf, threshold: u8, total_shards: u8) -> Result<()> {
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
    let file_bytes = tokio::fs::read(&file_path).await?;
    let file_hash = hashing::hash(&file_bytes);

    println!("Compressing...");
    let compressed = compression::compress(&file_bytes)?;
    let compression_ratio = if file_bytes.is_empty() {
        100.0
    } else {
        (compressed.len() as f64 / file_bytes.len() as f64) * 100.0
    };
    println!("Compression ratio: {:.2}%", compression_ratio);

    let passphrase = Password::new().with_prompt("Passphrase").interact()?;
    let salt = generate_salt();
    let salt_b64 = STANDARD.encode(salt);

    println!("Deriving key...");
    let key = derive_key(&passphrase, &salt)?;

    println!("Encrypting...");
    let encrypted = Cipher::new(key).encrypt(&compressed)?;

    println!("Fragmenting...");
    let fragmenter = Fragmenter::new(threshold, total_shards)?;
    let fragments = fragmenter.fragment(&encrypted)?;
    if fragments.len() != total_shards as usize {
        return Err(
            KeplrError::Crypto("fragment count did not match total shards".to_string()).into(),
        );
    }

    let config = Config::load(&config_file_path()?)?;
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
        FileStatus::Active,
    );
    let active_providers = config.providers[..total_shards as usize].to_vec();

    let multi_progress = MultiProgress::new();
    let upload_style =
        ProgressStyle::with_template("{spinner:.green} {msg} [{elapsed_precise}] {wide_bar}")
            .map_err(|err| KeplrError::Other(err.into()))?;

    let file_id = file_entry.id.clone();
    let mut upload_set = JoinSet::new();
    for ((provider_name, fragment_bytes), fragment_index) in active_providers
        .into_iter()
        .zip(fragments)
        .zip(0..total_shards)
    {
        let provider = load_provider(&provider_name).await?;
        let upload_file_name = file_name.clone();
        let upload_file_id = file_id.clone();
        let progress = multi_progress.add(ProgressBar::new_spinner());
        progress.set_style(upload_style.clone());
        progress.set_message(format!(
            "Uploading shard {} to {}",
            fragment_index + 1,
            provider_name
        ));
        progress.enable_steady_tick(std::time::Duration::from_millis(100));

        upload_set.spawn(async move {
            let provider_file_id = provider
                .upload(
                    &format!("{upload_file_name}.part{fragment_index}"),
                    &fragment_bytes,
                )
                .await?;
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

    let manifest_db_path = manifest_path()?;
    let mut uploaded_fragments = Vec::new();
    while let Some(result) = upload_set.join_next().await {
        match result {
            Ok(Ok(fragment)) => {
                uploaded_fragments.push(fragment);
            }
            Ok(Err(err)) => {
                eprintln!("Upload failed: {err}");
                eprintln!(
                    "Cleanup of already-uploaded fragments is not available in the current provider interface."
                );
                return Err(err.into());
            }
            Err(err) => {
                eprintln!("Upload task failed: {err}");
                eprintln!(
                    "Cleanup of already-uploaded fragments is not available in the current provider interface."
                );
                return Err(KeplrError::Provider {
                    provider: "upload".to_string(),
                    message: err.to_string(),
                }
                .into());
            }
        }
    }

    let manifest = Manifest::open(&manifest_db_path)?;
    for fragment in &uploaded_fragments {
        manifest.add_fragment(fragment)?;
    }
    manifest.add_file(&file_entry)?;

    println!();
    println!("File ID: {}", file_entry.id);
    for fragment in &uploaded_fragments {
        println!(
            "{} -> {} ({})",
            fragment.provider, fragment.provider_file_id, fragment.fragment_hash
        );
    }
    println!("To recover: keplr recover {}", file_entry.id);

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

async fn load_provider(name: &str) -> crate::error::Result<Box<dyn CloudProvider>> {
    match name {
        "google_drive" => Ok(Box::new(GoogleDriveProvider::new().await?)),
        "dropbox" => Ok(Box::new(DropboxProvider::new().await?)),
        "onedrive" => Ok(Box::new(OneDriveProvider::new().await?)),
        other => Err(KeplrError::Config(format!("unknown provider: {other}"))),
    }
}
