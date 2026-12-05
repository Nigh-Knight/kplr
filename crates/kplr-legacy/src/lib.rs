//! Bounded, offline legacy recovery. No provider, configuration, or migration code.
//! Inputs must be stable, self-contained exports in a trusted local directory.

#[cfg(not(unix))]
compile_error!("kplr-legacy currently requires Unix no-follow file access");

mod manifest;

use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use reed_solomon_erasure::galois_8::ReedSolomon;
use rustix::fs::{open, openat, Mode, OFlags};
use sha2::{Digest, Sha256};
use sharks::{Share, Sharks};
use std::{
    collections::BTreeSet,
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};
use zeroize::Zeroizing;

pub const MAX_FILE_BYTES: usize = 128 * 1024 * 1024;
pub const MAX_PASSPHRASE_BYTES: usize = 4096;
const MAX_ENCRYPTED_BYTES: usize = 129 * 1024 * 1024;
const MAX_FRAGMENT_BYTES: usize = 64 * 1024 * 1024;
const MAX_SHARD_WORK_BYTES: usize = 256 * 1024 * 1024;
const MAX_READ_BYTES: usize = 512 * 1024 * 1024;
const MAX_CHUNKS: usize = 256;
const MAX_FRAGMENTS: usize = 8192;

type Result<T> = std::result::Result<T, Error>;

/// Deliberately excludes filenames, provider data, SQL text, and secrets.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid or unsupported manifest metadata")]
    Manifest,
    #[error("manifest must be a stable, self-contained rollback-journal SQLite export")]
    ManifestSnapshot,
    #[error("input exceeds offline recovery limits")]
    Limit,
    #[error("file ID not found")]
    NotFound,
    #[error("unsafe input path or non-regular input file")]
    UnsafePath,
    #[error("could not read recovery input")]
    Input,
    #[error("not enough distinct, valid fragments")]
    InsufficientFragments,
    #[error("wrong passphrase or corrupt encrypted data")]
    Authentication,
    #[error("invalid compressed data or unsupported decompression window")]
    Compression,
    #[error("recovered file size or SHA-256 does not match manifest")]
    Integrity,
    #[error("passphrase must be nonempty UTF-8 and at most 4096 bytes")]
    Passphrase,
    #[error("output already exists; it was not changed")]
    OutputExists,
    #[error("could not create a new output file")]
    OutputCreate,
    #[error("output write failed; the newly created output may be incomplete")]
    OutputWrite,
}

impl From<rusqlite::Error> for Error {
    fn from(_: rusqlite::Error) -> Self {
        Self::Manifest
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct RecoveryReport {
    pub bytes: usize,
    pub chunks: usize,
}

/// Recover one exact UUID from an explicit manifest and UUID-named fragment directory.
/// No output is opened until authentication, decompression, size, and hash checks pass.
/// Existing output paths (including symlinks) are never overwritten. A disk I/O failure
/// can leave a NEW partial output, which is not automatically deleted.
pub fn recover(
    manifest_path: &Path,
    fragments_dir: &Path,
    file_id: &str,
    passphrase: &[u8],
    output: &Path,
) -> Result<RecoveryReport> {
    if passphrase.is_empty()
        || passphrase.len() > MAX_PASSPHRASE_BYTES
        || std::str::from_utf8(passphrase).is_err()
    {
        return Err(Error::Passphrase);
    }
    match std::fs::symlink_metadata(output) {
        Ok(_) => return Err(Error::OutputExists),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(Error::OutputCreate),
    }
    let record = manifest::load(manifest_path, file_id)?;
    let dir = open(
        fragments_dir,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| Error::UnsafePath)?;
    let params = Params::new(65_536, 3, 4, Some(32)).map_err(|_| Error::Manifest)?;
    let mut key = Zeroizing::new([0; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(passphrase, &record.salt, &mut *key)
        .map_err(|_| Error::Passphrase)?;
    let cipher = Aes256Gcm::new_from_slice(&*key).map_err(|_| Error::Authentication)?;
    let mut plaintext = Zeroizing::new(Vec::with_capacity(record.size));
    let mut read_budget = MAX_READ_BYTES;
    let mut encrypted_budget = MAX_SHARD_WORK_BYTES;
    for chunk in &record.chunks {
        let mut shards = vec![None; chunk.n];
        let mut share_x = BTreeSet::new();
        let mut have = 0;
        for fragment in &chunk.fragments {
            read_budget = read_budget.checked_sub(fragment.size).ok_or(Error::Limit)?;
            // openat anchors lookup to this directory; UUID validation forbids traversal.
            let fd = match openat(
                &dir,
                fragment.id.as_str(),
                OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
                Mode::empty(),
            ) {
                Ok(fd) => fd,
                Err(rustix::io::Errno::NOENT) => continue,
                Err(_) => return Err(Error::UnsafePath),
            };
            let file = File::from(fd);
            let stat = file.metadata().map_err(|_| Error::Input)?;
            if !stat.is_file() {
                return Err(Error::UnsafePath);
            }
            if stat.len() != fragment.size as u64 {
                continue;
            }
            let mut bytes = Vec::with_capacity(fragment.size);
            file.take(fragment.size as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| Error::Input)?;
            if bytes.len() != fragment.size || digest(&bytes) != fragment.hash {
                continue;
            }
            if chunk.scheme == manifest::Scheme::Shamir
                && (bytes[0] == 0 || !share_x.insert(bytes[0]))
            {
                continue;
            }
            shards[fragment.index] = Some(bytes);
            have += 1;
            if have == chunk.k {
                break;
            }
        }
        if have < chunk.k {
            return Err(Error::InsufficientFragments);
        }
        let encrypted = reconstruct(chunk, shards)?;
        encrypted_budget = encrypted_budget
            .checked_sub(encrypted.len())
            .ok_or(Error::Limit)?;
        if encrypted.len() < 28 || encrypted.len() > MAX_ENCRYPTED_BYTES {
            return Err(Error::Manifest);
        }
        let compressed = Zeroizing::new(
            cipher
                .decrypt(Nonce::from_slice(&encrypted[..12]), &encrypted[12..])
                .map_err(|_| Error::Authentication)?,
        );
        drop(encrypted);
        decompress_into(&compressed, &mut plaintext, record.size)?;
    }
    if plaintext.len() != record.size || digest(&plaintext) != record.hash {
        return Err(Error::Integrity);
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(output)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => Error::OutputExists,
            _ => Error::OutputCreate,
        })?;
    file.write_all(&plaintext).map_err(|_| Error::OutputWrite)?;
    file.sync_all().map_err(|_| Error::OutputWrite)?;
    Ok(RecoveryReport {
        bytes: plaintext.len(),
        chunks: record.chunks.len(),
    })
}

fn reconstruct(chunk: &manifest::Chunk, mut shards: Vec<Option<Vec<u8>>>) -> Result<Vec<u8>> {
    if chunk.scheme == manifest::Scheme::Shamir {
        let shares = shards
            .into_iter()
            .flatten()
            .map(|bytes| Share::try_from(bytes.as_slice()).map_err(|_| Error::Manifest))
            .collect::<Result<Vec<_>>>()?;
        return Sharks(chunk.k as u8)
            .recover(&shares)
            .map_err(|_| Error::InsufficientFragments);
    }
    if chunk.n > chunk.k {
        ReedSolomon::new(chunk.k, chunk.n - chunk.k)
            .map_err(|_| Error::Manifest)?
            .reconstruct_data(&mut shards)
            .map_err(|_| Error::InsufficientFragments)?;
    }
    let mut encrypted = Vec::with_capacity(chunk.encrypted_len);
    for shard in shards.iter().take(chunk.k) {
        let bytes = shard.as_ref().ok_or(Error::InsufficientFragments)?;
        let count = bytes.len().min(chunk.encrypted_len - encrypted.len());
        encrypted.extend_from_slice(&bytes[..count]);
        if bytes[count..].iter().any(|b| *b != 0) {
            return Err(Error::Integrity);
        }
    }
    if encrypted.len() != chunk.encrypted_len {
        return Err(Error::Manifest);
    }
    Ok(encrypted)
}

fn decompress_into(compressed: &[u8], output: &mut Vec<u8>, limit: usize) -> Result<()> {
    let mut decoder = zstd::stream::read::Decoder::with_buffer(compressed)
        .map_err(|_| Error::Compression)?
        .single_frame();
    decoder.window_log_max(27).map_err(|_| Error::Compression)?;
    let mut buf = Zeroizing::new([0; 16 * 1024]);
    loop {
        let read = decoder.read(&mut *buf).map_err(|_| Error::Compression)?;
        if read == 0 {
            break;
        }
        if read > limit.saturating_sub(output.len()) {
            return Err(Error::Limit);
        }
        output.extend_from_slice(&buf[..read]);
    }
    // Legacy produced exactly one frame per chunk; reject extra frames/trailing bytes.
    if !decoder.finish().is_empty() {
        return Err(Error::Compression);
    }
    Ok(())
}

fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decompression_is_bounded_and_rejects_trailing_data() {
        let data = zstd::encode_all(&vec![42; 65536][..], 3).unwrap();
        let mut out = Vec::new();
        assert!(matches!(
            decompress_into(&data, &mut out, 100),
            Err(Error::Limit)
        ));
        assert!(out.len() <= 100);
        let mut trailing = data.clone();
        trailing.push(0);
        assert!(matches!(
            decompress_into(&trailing, &mut Vec::new(), 65536),
            Err(Error::Compression)
        ));
        let mut concatenated = data.clone();
        concatenated.extend(&data);
        assert!(decompress_into(&concatenated, &mut Vec::new(), 131072).is_err());
        assert!(decompress_into(&data[..data.len() - 1], &mut Vec::new(), 65536).is_err());
    }
}
