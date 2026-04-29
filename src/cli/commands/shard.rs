use std::cmp::min;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use indicatif::{ProgressBar, ProgressStyle};
use sha2::{Digest, Sha256};
use tokio::io::AsyncReadExt;
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::cli::prompts::prompt_masked_passphrase;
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

enum ProcessOutcome {
    Completed(String),
    Skipped(String),
}

#[derive(Debug, Clone)]
struct InputFile {
    path: PathBuf,
    display_name: String,
}

struct FileResult {
    outcome: ProcessOutcome,
}

pub async fn run(inputs: Vec<PathBuf>, delete_after_upload: bool) -> Result<()> {
    if inputs.is_empty() {
        return Err(KeplrError::Config("at least one file path is required".to_string()).into());
    }

    let files = expand_input_paths(inputs)?;
    if files.is_empty() {
        return Err(KeplrError::NotFound("no matching files found".to_string()).into());
    }

    let config = Config::load_async(&config_file_path_async().await?).await?;
    let threshold = config.default_threshold;
    let total_shards = config.default_total_shards;
    if config.providers.len() < total_shards as usize {
        return Err(KeplrError::Config(format!(
            "not enough configured providers: have {}, need {}",
            config.providers.len(),
            total_shards
        ))
        .into());
    }

    let chunk_size = usize::try_from(config.chunk_size)
        .map_err(|_| KeplrError::Config("chunk size exceeds platform limits".to_string()))?;
    let active_providers = config.providers[..total_shards as usize].to_vec();
    let manifest_db_path = manifest_path_async().await?;
    let passphrase = prompt_masked_passphrase("Passphrase")?;
    let progress = ProgressBar::new(files.len() as u64);
    progress.set_style(
        ProgressStyle::with_template("{spinner:.green} [{pos}/{len}] {msg}")
            .map_err(|err| KeplrError::Other(err.into()))?,
    );
    progress.enable_steady_tick(Duration::from_millis(100));

    let mut failures = 0usize;
    let mut results = Vec::new();
    for input_file in files {
        progress.set_message(format!("Preparing {}", input_file.path.display()));
        match process_file(
            &input_file,
            &passphrase,
            threshold,
            total_shards,
            delete_after_upload,
            config.max_file_size,
            chunk_size,
            &active_providers,
            &manifest_db_path,
            &progress,
        )
        .await
        {
            Ok(ProcessOutcome::Completed(file_id)) => {
                results.push(FileResult {
                    outcome: ProcessOutcome::Completed(file_id),
                });
            }
            Ok(ProcessOutcome::Skipped(existing_file_id)) => {
                results.push(FileResult {
                    outcome: ProcessOutcome::Skipped(existing_file_id),
                });
            }
            Err(err) => {
                failures += 1;
                progress.println(format!(
                    "Failed to shard {}: {}",
                    input_file.path.display(),
                    err
                ));
            }
        }
        progress.inc(1);
    }

    progress.finish_with_message("Sharding complete");

    let mut completed = 0usize;
    let mut skipped = 0usize;
    let mut ids = Vec::new();
    for result in results {
        match result.outcome {
            ProcessOutcome::Completed(file_id) => {
                completed += 1;
                ids.push(file_id);
            }
            ProcessOutcome::Skipped(existing_file_id) => {
                skipped += 1;
                ids.push(existing_file_id);
            }
        }
    }

    if completed > 0 || skipped > 0 {
        println!(
            "Shard summary: completed={}, skipped={}, failed={}, ids={}",
            completed,
            skipped,
            failures,
            ids.join(",")
        );
    }

    if failures > 0 {
        return Err(anyhow!("{failures} file(s) failed during sharding"));
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn process_file(
    input_file: &InputFile,
    passphrase: &str,
    threshold: u8,
    total_shards: u8,
    delete_after_upload: bool,
    max_file_size: u64,
    chunk_size: usize,
    active_providers: &[String],
    manifest_db_path: &Path,
    progress: &ProgressBar,
) -> Result<ProcessOutcome> {
    let total_start = Instant::now();
    let file_path = &input_file.path;
    verify_input_file(file_path).await?;

    let metadata = tokio::fs::metadata(file_path).await?;
    let file_size = metadata.len();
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

    progress.set_message(format!("Hashing {file_name}"));
    let file_hash = hash_file(file_path).await?;

    if let Some(existing) =
        Manifest::open(manifest_db_path)?.find_active_file_by_hash(&file_hash)?
    {
        return Ok(ProcessOutcome::Skipped(existing.id));
    }

    let salt = generate_salt();
    let salt_b64 = STANDARD.encode(salt);

    progress.set_message(format!("Deriving key for {file_name}"));
    let key = derive_key(passphrase, &salt)?;
    let cipher = Cipher::new(key);
    let fragmenter = Fragmenter::new(threshold, total_shards)?;

    let file_entry = FileEntry::new(
        input_file.display_name.clone(),
        file_size,
        file_hash,
        threshold,
        total_shards,
        salt_b64,
        FileStatus::Uploading,
    );
    Manifest::open(manifest_db_path)?.add_file(&file_entry)?;

    let mut file = tokio::fs::File::open(file_path).await?;
    let chunk_count = if file_size == 0 {
        1
    } else {
        ((file_size - 1) / chunk_size as u64) + 1
    };

    for chunk_index in 0..chunk_count {
        let bytes_remaining = file_size.saturating_sub(chunk_index * chunk_size as u64);
        let current_chunk_len = min(bytes_remaining, chunk_size as u64) as usize;

        let mut chunk = vec![0u8; current_chunk_len];
        if current_chunk_len > 0 {
            file.read_exact(&mut chunk).await?;
        }

        progress.set_message(format!(
            "Processing {} chunk {}/{}",
            file_name,
            chunk_index + 1,
            chunk_count
        ));

        let compressed = compression::compress(&chunk)?;

        let encrypted = cipher.encrypt(&compressed)?;

        upload_chunk(
            &file_name,
            &file_entry.id,
            chunk_index as u32,
            active_providers,
            fragmenter.fragment(&encrypted)?,
            manifest_db_path,
            progress,
            chunk_count,
        )
        .await?;
    }

    Manifest::open(manifest_db_path)?.update_file_status(&file_entry.id, FileStatus::Active)?;

    if delete_after_upload {
        tokio::fs::remove_file(file_path).await?;
    }

    progress.set_message(format!(
        "Completed {} in {}",
        file_name,
        format_duration(total_start.elapsed())
    ));

    Ok(ProcessOutcome::Completed(file_entry.id))
}

async fn upload_chunk(
    file_name: &str,
    file_id: &str,
    chunk_index: u32,
    active_providers: &[String],
    fragment_bytes: Vec<Vec<u8>>,
    manifest_db_path: &Path,
    progress: &ProgressBar,
    chunk_count: u64,
) -> Result<Vec<Fragment>> {
    progress.set_message(format!(
        "Uploading {} chunk {}/{}",
        file_name,
        chunk_index + 1,
        chunk_count
    ));

    let mut upload_set = JoinSet::new();
    for ((provider_name, bytes), fragment_index) in active_providers
        .iter()
        .cloned()
        .zip(fragment_bytes.into_iter())
        .zip(0..active_providers.len())
    {
        let remote_name = format!(
            "{file_name}.chunk{:04}.part{:02}",
            chunk_index, fragment_index
        );
        let upload_file_id = file_id.to_string();
        let (progress_tx, mut progress_rx) = mpsc::unbounded_channel();

        upload_set.spawn(async move {
            let progress_task =
                tokio::spawn(async move { while progress_rx.recv().await.is_some() {} });

            let provider = load_provider(&provider_name).await?;
            let provider_file_id = provider
                .upload(&remote_name, &bytes, Some(progress_tx))
                .await?;

            progress_task
                .await
                .map_err(|err| KeplrError::Other(anyhow::Error::new(err)))?;

            Ok::<_, KeplrError>(Fragment {
                id: uuid::Uuid::new_v4().to_string(),
                file_id: upload_file_id,
                chunk_index,
                fragment_index: fragment_index as u8,
                provider: provider_name,
                provider_file_id,
                fragment_size: bytes.len() as u64,
                fragment_hash: hashing::hash(&bytes),
            })
        });
    }

    let mut uploaded_fragments = Vec::new();
    while let Some(result) = upload_set.join_next().await {
        match result {
            Ok(Ok(fragment)) => {
                Manifest::open(manifest_db_path)?.add_fragment(&fragment)?;
                uploaded_fragments.push(fragment);
            }
            Ok(Err(err)) => {
                return Err(err.into());
            }
            Err(err) => {
                return Err(KeplrError::Other(anyhow::Error::new(err)).into());
            }
        }
    }

    uploaded_fragments.sort_by_key(|fragment| fragment.fragment_index);
    Ok(uploaded_fragments)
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

async fn hash_file(file_path: &Path) -> Result<String> {
    let mut file = tokio::fs::File::open(file_path).await?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];

    loop {
        let read = file.read(&mut buffer).await?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }

    Ok(hex::encode(hasher.finalize()))
}

fn expand_input_paths(inputs: Vec<PathBuf>) -> Result<Vec<InputFile>> {
    let mut expanded = Vec::new();
    let mut seen = HashSet::new();

    for input in inputs {
        let pattern = input.to_string_lossy();
        if has_glob_pattern(&pattern) {
            let matches = expand_pattern(&input)?;
            if matches.is_empty() {
                return Err(KeplrError::NotFound(pattern.into_owned()).into());
            }
            for path in matches {
                push_input_path(&mut expanded, &mut seen, path, None)?;
            }
        } else {
            push_input_path(&mut expanded, &mut seen, input, None)?;
        }
    }

    Ok(expanded)
}

fn push_input_path(
    expanded: &mut Vec<InputFile>,
    seen: &mut HashSet<PathBuf>,
    path: PathBuf,
    relative_root: Option<&Path>,
) -> Result<()> {
    let canonical = std::fs::canonicalize(&path).map_err(KeplrError::File)?;
    let metadata = std::fs::metadata(&canonical).map_err(KeplrError::File)?;

    if metadata.is_dir() {
        collect_directory_files(
            expanded,
            seen,
            &canonical,
            relative_root.unwrap_or(&canonical),
        )?;
        return Ok(());
    }

    if seen.insert(canonical) {
        let display_name = relative_root
            .and_then(|root| path.strip_prefix(root).ok())
            .map(normalize_display_name)
            .unwrap_or_else(|| default_display_name(&path));
        expanded.push(InputFile { path, display_name });
    }
    Ok(())
}

fn collect_directory_files(
    expanded: &mut Vec<InputFile>,
    seen: &mut HashSet<PathBuf>,
    directory: &Path,
    root: &Path,
) -> Result<()> {
    let mut entries = std::fs::read_dir(directory)
        .map_err(KeplrError::File)?
        .collect::<std::io::Result<Vec<_>>>()
        .map_err(KeplrError::File)?;
    entries.sort_by_key(|entry| entry.path());

    for entry in entries {
        let path = entry.path();
        let metadata = entry.metadata().map_err(KeplrError::File)?;
        if metadata.is_dir() {
            collect_directory_files(expanded, seen, &path, root)?;
        } else if metadata.is_file() {
            push_input_path(expanded, seen, path, Some(root))?;
        }
    }

    Ok(())
}

fn default_display_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn normalize_display_name(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn has_glob_pattern(input: &str) -> bool {
    input.contains('*') || input.contains('?')
}

fn expand_pattern(pattern: &Path) -> Result<Vec<PathBuf>> {
    let pattern_str = pattern.to_string_lossy();
    let is_absolute = pattern.is_absolute();
    let parts = pattern_str
        .split('/')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();

    let mut current = vec![if is_absolute {
        PathBuf::from("/")
    } else {
        PathBuf::from(".")
    }];

    for part in parts {
        let mut next = Vec::new();
        for base in current {
            if has_glob_pattern(part) {
                let entries = std::fs::read_dir(&base).map_err(KeplrError::File)?;
                for entry in entries {
                    let entry = entry.map_err(KeplrError::File)?;
                    let file_name = entry.file_name();
                    let candidate = file_name.to_string_lossy();
                    if wildcard_match(part, &candidate) {
                        next.push(base.join(file_name));
                    }
                }
            } else {
                next.push(base.join(part));
            }
        }
        current = next;
    }

    current.sort();
    Ok(current)
}

fn wildcard_match(pattern: &str, candidate: &str) -> bool {
    let pattern = pattern.as_bytes();
    let candidate = candidate.as_bytes();
    let (mut p, mut c) = (0usize, 0usize);
    let mut star = None;
    let mut match_index = 0usize;

    while c < candidate.len() {
        if p < pattern.len() && (pattern[p] == b'?' || pattern[p] == candidate[c]) {
            p += 1;
            c += 1;
        } else if p < pattern.len() && pattern[p] == b'*' {
            star = Some(p);
            match_index = c;
            p += 1;
        } else if let Some(star_index) = star {
            p = star_index + 1;
            match_index += 1;
            c = match_index;
        } else {
            return false;
        }
    }

    while p < pattern.len() && pattern[p] == b'*' {
        p += 1;
    }

    p == pattern.len()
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tempfile::tempdir;

    use super::{expand_input_paths, wildcard_match};

    #[test]
    fn wildcard_match_supports_star() {
        assert!(wildcard_match("*.mp4", "holiday.mp4"));
        assert!(!wildcard_match("*.mp4", "holiday.mov"));
    }

    #[test]
    fn wildcard_match_supports_question_mark() {
        assert!(wildcard_match("file?.txt", "file1.txt"));
        assert!(!wildcard_match("file?.txt", "file10.txt"));
    }

    #[test]
    fn expand_input_paths_deduplicates_same_file() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("archive.txt");
        std::fs::write(&file_path, "hello").unwrap();

        let original_dir = std::env::current_dir().unwrap();
        std::env::set_current_dir(dir.path()).unwrap();

        let expanded = expand_input_paths(vec![
            PathBuf::from("archive.txt"),
            PathBuf::from("./archive.txt"),
        ])
        .unwrap();

        std::env::set_current_dir(original_dir).unwrap();

        assert_eq!(expanded.len(), 1);
        assert_eq!(expanded[0].display_name, "archive.txt");
    }

    #[test]
    fn expand_input_paths_recurses_directories_with_relative_names() {
        let dir = tempdir().unwrap();
        let nested_dir = dir.path().join("photos/2026");
        std::fs::create_dir_all(&nested_dir).unwrap();
        std::fs::write(dir.path().join("photos/root.txt"), "root").unwrap();
        std::fs::write(nested_dir.join("trip.txt"), "trip").unwrap();

        let expanded = expand_input_paths(vec![dir.path().join("photos")]).unwrap();

        assert_eq!(expanded.len(), 2);
        assert_eq!(expanded[0].display_name, "2026/trip.txt");
        assert_eq!(expanded[1].display_name, "root.txt");
    }

    #[test]
    fn expand_input_paths_deduplicates_directory_and_direct_file_overlap() {
        let dir = tempdir().unwrap();
        let nested_dir = dir.path().join("docs");
        std::fs::create_dir_all(&nested_dir).unwrap();
        let file_path = nested_dir.join("note.txt");
        std::fs::write(&file_path, "note").unwrap();

        let expanded = expand_input_paths(vec![dir.path().join("docs"), file_path]).unwrap();

        assert_eq!(expanded.len(), 1);
    }
}
