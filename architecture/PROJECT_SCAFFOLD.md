# keplr v1 Project Scaffold

**For:** Codex / Claude Code  
**Purpose:** Exact specification of what files to create and what's in them  

---

## 1. Folder Structure

Create this exact structure:

```
keplr/
├── Cargo.toml
├── Cargo.lock              (auto-generated)
├── .gitignore
├── README.md
├── src/
│   ├── main.rs             (CLI entry point)
│   ├── lib.rs              (library exports)
│   ├── error.rs            (KeplrError type)
│   ├── cli/
│   │   ├── mod.rs
│   │   └── commands/
│   │       ├── mod.rs
│   │       ├── init.rs
│   │       ├── shard.rs
│   │       ├── recover.rs
│   │       ├── list.rs
│   │       └── status.rs
│   ├── crypto/
│   │   ├── mod.rs
│   │   ├── encryption.rs
│   │   ├── compression.rs
│   │   ├── fragmentation.rs
│   │   ├── hashing.rs
│   │   └── key_derivation.rs
│   ├── storage/
│   │   ├── mod.rs
│   │   ├── manifest.rs
│   │   ├── config.rs
│   │   └── secrets.rs
│   ├── providers/
│   │   ├── mod.rs
│   │   ├── trait_def.rs
│   │   ├── google_drive.rs
│   │   ├── dropbox.rs
│   │   ├── onedrive.rs
│   │   ├── mega.rs
│   │   ├── box.rs
│   │   ├── mediafire.rs
│   │   ├── yandex_disk.rs
│   │   └── koofr.rs
│   └── models/
│       ├── mod.rs
│       ├── file_entry.rs
│       └── fragment.rs
└── tests/
    ├── crypto_tests.rs
    └── e2e_tests.rs        (manual, with real providers)
```

---

## 2. Cargo.toml

```toml
[package]
name = "keplr"
version = "0.1.0"
edition = "2021"
authors = ["Your Name <you@email.com>"]
description = "Encrypted distributed backup using Shamir's Secret Sharing"
license = "MIT"
readme = "README.md"

[[bin]]
name = "keplr"
path = "src/main.rs"

[dependencies]
# CLI
clap = { version = "4.4", features = ["derive"] }
indicatif = "0.17"           # Progress bars
colored = "2.1"              # Colored terminal output
dialoguer = "0.11"           # Interactive prompts (passphrase, etc.)

# Async runtime
tokio = { version = "1.35", features = ["full"] }
async-trait = "0.1"

# Crypto
aes-gcm = "0.10"
argon2 = "0.5"
sharks = "0.5"               # Shamir's Secret Sharing
sha2 = "0.10"
rand = "0.8"
zstd = "0.13"

# Serialization
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
toml = "0.8"
base64 = "0.21"

# Database
rusqlite = { version = "0.31", features = ["bundled"] }

# HTTP & OAuth
reqwest = { version = "0.11", features = ["json", "multipart", "stream"] }
oauth2 = "4.4"
url = "2.5"

# Utilities
chrono = { version = "0.4", features = ["serde"] }
uuid = { version = "1.6", features = ["v4", "serde"] }
anyhow = "1.0"
thiserror = "1.0"
dirs = "5.0"                 # Find ~/.config etc.
shellexpand = "3.1"          # Expand ~ in paths

# Logging (optional but useful)
tracing = "0.1"
tracing-subscriber = "0.3"

[dev-dependencies]
tempfile = "3.8"
mockito = "1.2"

[profile.release]
opt-level = 3
lto = true
strip = true
```

---

## 3. Module Specifications

### 3.1 `src/main.rs`

```rust
// Entry point. Parses CLI args, dispatches to commands.

use clap::Parser;
use keplr::cli::Cli;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize logging
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("keplr=info".parse()?)
        )
        .init();

    // Parse and run
    let cli = Cli::parse();
    cli.run().await
}
```

### 3.2 `src/error.rs`

```rust
// Central error type. ALL errors flow through this.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum KeplrError {
    #[error("Crypto error: {0}")]
    Crypto(String),

    #[error("Provider error ({provider}): {message}")]
    Provider {
        provider: String,
        message: String,
    },

    #[error("Storage error: {0}")]
    Storage(String),

    #[error("Config error: {0}")]
    Config(String),

    #[error("File error: {0}")]
    File(#[from] std::io::Error),

    #[error("Insufficient fragments: have {have}, need {need}")]
    InsufficientFragments { have: usize, need: usize },

    #[error("File too large: {size} bytes (max: {max} bytes)")]
    FileTooLarge { size: u64, max: u64 },

    #[error("Authentication failed for {provider}")]
    AuthFailed { provider: String },

    #[error("File not found: {0}")]
    NotFound(String),

    #[error("Other: {0}")]
    Other(#[from] anyhow::Error),
}

pub type Result<T> = std::result::Result<T, KeplrError>;
```

### 3.3 `src/cli/mod.rs`

```rust
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "keplr")]
#[command(about = "Encrypted distributed backup", version)]
pub struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// First-time setup
    Init,

    /// Encrypt and distribute one or more files across providers
    Shard {
        /// Paths to files or directories to back up; shell-expanded globs such as *.mp4 are supported
        files: Vec<PathBuf>,

        /// Threshold (default: 2)
        #[arg(short = 't', long, default_value = "2")]
        threshold: u8,

        /// Total shards (default: 3)
        #[arg(short = 'n', long, default_value = "3")]
        total_shards: u8,

        /// Delete each local source file after successful upload and manifest write
        #[arg(long)]
        delete_after_upload: bool,
    },

    /// Recover a backed-up file
    Recover {
        /// File ID from `keplr list`
        file_id: String,

        /// Output path (default: original filename in current dir)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },

    /// List all backed-up files
    List,

    /// Check provider health
    Status,
}

impl Cli {
    pub async fn run(self) -> anyhow::Result<()> {
        match self.command {
            Commands::Init => commands::init::run().await,
            Commands::Shard { files, threshold, total_shards, delete_after_upload } => {
                commands::shard::run(files, threshold, total_shards, delete_after_upload).await
            }
            Commands::Recover { file_id, output } => {
                commands::recover::run(file_id, output).await
            }
            Commands::List => commands::list::run().await,
            Commands::Status => commands::status::run().await,
        }
    }
}
```

### 3.4 `src/crypto/encryption.rs`

```rust
// AES-256-GCM wrapper. Authenticated encryption.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use rand::RngCore;
use crate::error::{KeplrError, Result};

pub struct Cipher {
    key: [u8; 32],
}

impl Cipher {
    pub fn new(key: [u8; 32]) -> Self {
        Self { key }
    }

    /// Encrypts plaintext. Returns: nonce (12 bytes) || ciphertext || tag (16 bytes)
    pub fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>> {
        // Generate random 96-bit nonce
        let mut nonce_bytes = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);

        // Create cipher and encrypt
        let cipher = Aes256Gcm::new_from_slice(&self.key)
            .map_err(|e| KeplrError::Crypto(format!("Cipher init failed: {}", e)))?;

        let ciphertext = cipher
            .encrypt(nonce, plaintext)
            .map_err(|e| KeplrError::Crypto(format!("Encryption failed: {}", e)))?;

        // Prepend nonce
        let mut result = Vec::with_capacity(12 + ciphertext.len());
        result.extend_from_slice(&nonce_bytes);
        result.extend_from_slice(&ciphertext);

        Ok(result)
    }

    /// Decrypts data in format: nonce (12 bytes) || ciphertext || tag (16 bytes)
    pub fn decrypt(&self, data: &[u8]) -> Result<Vec<u8>> {
        if data.len() < 12 + 16 {
            return Err(KeplrError::Crypto("Ciphertext too short".to_string()));
        }

        let nonce = Nonce::from_slice(&data[..12]);
        let ciphertext = &data[12..];

        let cipher = Aes256Gcm::new_from_slice(&self.key)
            .map_err(|e| KeplrError::Crypto(format!("Cipher init failed: {}", e)))?;

        cipher
            .decrypt(nonce, ciphertext)
            .map_err(|e| KeplrError::Crypto(format!("Decryption failed: {}", e)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encrypt_decrypt_roundtrip() {
        let key = [42u8; 32];
        let cipher = Cipher::new(key);

        let plaintext = b"Hello, keplr!";
        let ciphertext = cipher.encrypt(plaintext).unwrap();
        let decrypted = cipher.decrypt(&ciphertext).unwrap();

        assert_eq!(plaintext.to_vec(), decrypted);
    }

    #[test]
    fn test_wrong_key_fails() {
        let key1 = [42u8; 32];
        let key2 = [43u8; 32];

        let cipher1 = Cipher::new(key1);
        let cipher2 = Cipher::new(key2);

        let plaintext = b"secret";
        let ciphertext = cipher1.encrypt(plaintext).unwrap();
        let result = cipher2.decrypt(&ciphertext);

        assert!(result.is_err());
    }
}
```

### 3.5 `src/crypto/key_derivation.rs`

```rust
// Argon2id key derivation. Brute-force resistant.

use argon2::{Argon2, Algorithm, Version, Params};
use rand::RngCore;
use crate::error::{KeplrError, Result};

pub fn derive_key(passphrase: &str, salt: &[u8; 16]) -> Result<[u8; 32]> {
    let params = Params::new(
        65536,  // Memory cost: 64 MiB
        3,      // Time cost: 3 iterations
        4,      // Parallelism: 4 threads
        Some(32) // Output length: 32 bytes
    ).map_err(|e| KeplrError::Crypto(format!("Argon2 params: {}", e)))?;

    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);

    let mut key = [0u8; 32];
    argon2.hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|e| KeplrError::Crypto(format!("KDF failed: {}", e)))?;

    Ok(key)
}

pub fn generate_salt() -> [u8; 16] {
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    salt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_same_password_same_salt_same_key() {
        let salt = [1u8; 16];
        let key1 = derive_key("password", &salt).unwrap();
        let key2 = derive_key("password", &salt).unwrap();
        assert_eq!(key1, key2);
    }

    #[test]
    fn test_different_salt_different_key() {
        let salt1 = [1u8; 16];
        let salt2 = [2u8; 16];
        let key1 = derive_key("password", &salt1).unwrap();
        let key2 = derive_key("password", &salt2).unwrap();
        assert_ne!(key1, key2);
    }
}
```

### 3.6 `src/crypto/fragmentation.rs`

```rust
// Shamir's Secret Sharing using sharks crate.

use sharks::{Sharks, Share};
use crate::error::{KeplrError, Result};

pub struct Fragmenter {
    threshold: u8,
    total_shards: u8,
}

impl Fragmenter {
    pub fn new(threshold: u8, total_shards: u8) -> Result<Self> {
        if threshold > total_shards {
            return Err(KeplrError::Crypto(
                format!("Threshold {} > total {}", threshold, total_shards)
            ));
        }
        if threshold < 2 {
            return Err(KeplrError::Crypto(
                "Threshold must be at least 2".to_string()
            ));
        }
        Ok(Self { threshold, total_shards })
    }

    pub fn fragment(&self, data: &[u8]) -> Result<Vec<Vec<u8>>> {
        let sharks = Sharks(self.threshold);
        let shares: Vec<Share> = sharks
            .dealer(data)
            .take(self.total_shards as usize)
            .collect();

        Ok(shares.iter().map(|s| Vec::from(s)).collect())
    }

    pub fn reconstruct(&self, fragments: &[Vec<u8>]) -> Result<Vec<u8>> {
        if fragments.len() < self.threshold as usize {
            return Err(KeplrError::InsufficientFragments {
                have: fragments.len(),
                need: self.threshold as usize,
            });
        }

        let shares: Result<Vec<Share>> = fragments
            .iter()
            .map(|f| {
                Share::try_from(f.as_slice())
                    .map_err(|e| KeplrError::Crypto(format!("Invalid share: {:?}", e)))
            })
            .collect();

        let shares = shares?;
        let sharks = Sharks(self.threshold);

        sharks.recover(shares.iter())
            .map_err(|e| KeplrError::Crypto(format!("Reconstruction failed: {:?}", e)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fragment_reconstruct_2of3() {
        let data = b"this is a secret message";
        let frag = Fragmenter::new(2, 3).unwrap();
        let fragments = frag.fragment(data).unwrap();
        assert_eq!(fragments.len(), 3);

        // Reconstruct from any 4
        let recovered = frag
            .reconstruct(&[
                fragments[0].clone(),
                fragments[1].clone(),
                fragments[2].clone(),
                fragments[3].clone(),
            ])
            .unwrap();
        assert_eq!(recovered, data);

        // Reconstruct from different 4
        let recovered = frag
            .reconstruct(&[
                fragments[1].clone(),
                fragments[3].clone(),
                fragments[5].clone(),
                fragments[7].clone(),
            ])
            .unwrap();
        assert_eq!(recovered, data);
    }

    #[test]
    fn test_below_threshold_fails() {
        let data = b"secret";
        let frag = Fragmenter::new(4, 8).unwrap();
        let fragments = frag.fragment(data).unwrap();

        let result = frag.reconstruct(&fragments[0..3]);
        assert!(result.is_err());
    }
}
```

### 3.7 `src/crypto/compression.rs`

```rust
use crate::error::{KeplrError, Result};

pub fn compress(data: &[u8]) -> Result<Vec<u8>> {
    zstd::encode_all(data, 3)
        .map_err(|e| KeplrError::Crypto(format!("Compression failed: {}", e)))
}

pub fn decompress(data: &[u8]) -> Result<Vec<u8>> {
    zstd::decode_all(data)
        .map_err(|e| KeplrError::Crypto(format!("Decompression failed: {}", e)))
}
```

### 3.8 `src/crypto/hashing.rs`

```rust
use sha2::{Sha256, Digest};

pub fn hash(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let result = hasher.finalize();
    hex::encode(result)
}
```

### 3.9 `src/storage/manifest.rs`

```rust
// SQLite manifest. Tracks all backed-up files, chunks, and fragments.

use rusqlite::{Connection, params};
use crate::error::{KeplrError, Result};
use crate::models::{FileEntry, Fragment};

pub struct Manifest {
    conn: Connection,
}

impl Manifest {
    pub fn open(path: &std::path::Path) -> Result<Self> {
        let conn = Connection::open(path)
            .map_err(|e| KeplrError::Storage(format!("Open DB: {}", e)))?;

        let manifest = Self { conn };
        manifest.init_schema()?;
        Ok(manifest)
    }

    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch("
            CREATE TABLE IF NOT EXISTS files (
                id TEXT PRIMARY KEY,
                original_name TEXT NOT NULL,
                file_size INTEGER NOT NULL,
                file_hash TEXT NOT NULL,
                chunk_count INTEGER NOT NULL,
                threshold INTEGER NOT NULL,
                total_shards INTEGER NOT NULL,
                kdf_salt TEXT NOT NULL,
                created_at TEXT NOT NULL,
                status TEXT DEFAULT 'active'
            );

            CREATE TABLE IF NOT EXISTS fragments (
                id TEXT PRIMARY KEY,
                file_id TEXT NOT NULL,
                chunk_index INTEGER NOT NULL,
                fragment_index INTEGER NOT NULL,
                provider TEXT NOT NULL,
                provider_file_id TEXT NOT NULL,
                fragment_size INTEGER NOT NULL,
                fragment_hash TEXT NOT NULL,
                FOREIGN KEY (file_id) REFERENCES files(id)
            );

            CREATE INDEX IF NOT EXISTS idx_fragments_file_id ON fragments(file_id);
        ").map_err(|e| KeplrError::Storage(format!("Schema init: {}", e)))?;

        Ok(())
    }

    pub fn add_file(&self, file: &FileEntry) -> Result<()> {
        self.conn.execute(
            "INSERT INTO files (id, original_name, file_size, file_hash, chunk_count, threshold, total_shards, kdf_salt, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                &file.id,
                &file.original_name,
                file.file_size as i64,
                &file.file_hash,
                file.chunk_count as i64,
                file.threshold as i64,
                file.total_shards as i64,
                &file.kdf_salt,
                file.created_at.to_rfc3339(),
            ],
        ).map_err(|e| KeplrError::Storage(format!("Insert file: {}", e)))?;
        Ok(())
    }

    pub fn add_fragment(&self, fragment: &Fragment) -> Result<()> {
        self.conn.execute(
            "INSERT INTO fragments (id, file_id, chunk_index, fragment_index, provider, provider_file_id, fragment_size, fragment_hash) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                &fragment.id,
                &fragment.file_id,
                fragment.chunk_index as i64,
                fragment.fragment_index as i64,
                &fragment.provider,
                &fragment.provider_file_id,
                fragment.fragment_size as i64,
                &fragment.fragment_hash,
            ],
        ).map_err(|e| KeplrError::Storage(format!("Insert fragment: {}", e)))?;
        Ok(())
    }

    pub fn get_file(&self, file_id: &str) -> Result<FileEntry> {
        // Implementation here
        todo!()
    }

    pub fn get_fragments(&self, file_id: &str) -> Result<Vec<Fragment>> {
        // Implementation here
        todo!()
    }

    pub fn list_files(&self) -> Result<Vec<FileEntry>> {
        // Implementation here
        todo!()
    }
}
```

### 3.10 `src/providers/trait_def.rs`

```rust
// All providers implement this trait.

use async_trait::async_trait;
use crate::error::Result;

#[async_trait]
pub trait CloudProvider: Send + Sync {
    /// Provider name (e.g., "google_drive")
    fn name(&self) -> &str;

    /// Upload data, return provider's file ID
    async fn upload(&self, file_name: &str, data: &[u8]) -> Result<String>;

    /// Download data by provider's file ID
    async fn download(&self, file_id: &str) -> Result<Vec<u8>>;

    /// Get storage usage info
    async fn quota(&self) -> Result<Quota>;

    /// Check if provider is reachable
    async fn ping(&self) -> Result<bool>;
}

#[derive(Debug, Clone)]
pub struct Quota {
    pub used_bytes: u64,
    pub total_bytes: u64,
}
```

---

## 4. Critical Implementation Notes

### Pattern 1: Use `tokio::join!` for concurrent uploads
```rust
// In shard.rs - upload to all 8 providers in parallel
let upload_results = futures::future::join_all(
    providers
        .iter()
        .zip(fragments.iter())
        .map(|(provider, fragment)| provider.upload(&file_name, fragment))
).await;
```

### Pattern 2: Always use `Result` propagation
```rust
// Bad
let x = something().unwrap();  // PANICS in production

// Good
let x = something()?;  // Propagates error properly
```

### Pattern 3: Don't load file twice
```rust
// Bad
let data = std::fs::read(&path)?;
let size = std::fs::metadata(&path)?.len();

// Good
let data = std::fs::read(&path)?;
let size = data.len() as u64;
```

### Pattern 4: Verify file size BEFORE reading
```rust
let metadata = std::fs::metadata(&path)?;
if metadata.len() > 10_737_418_240 {  // 10 GB
    return Err(KeplrError::FileTooLarge { 
        size: metadata.len(), 
        max: 10_737_418_240 
    });
}
// Then read and process the file one <=1GB chunk at a time.
```

---

## 5. Codex Prompts to Use

When you start each module, use these prompts:

**For crypto layer:**
> "Implement the crypto module for keplr. Use aes-gcm for encryption, argon2 for KDF, sharks for Shamir's Secret Sharing, and zstd for compression. Follow the spec in PROJECT_SCAFFOLD.md. Include unit tests."

**For Google Drive:**
> "Implement the GoogleDrive provider for keplr. Use the oauth2 crate for auth, reqwest for HTTP. Upload to appDataFolder. Implement the CloudProvider trait. Handle token refresh."

**For CLI commands:**
> "Implement the `shard` command for keplr. Take one or more file paths, support files up to 10GB by splitting them into sequential chunks of at most 1GB, compress each chunk with zstd, encrypt with AES-256-GCM, fragment each encrypted chunk with Shamir 4-of-8, upload one fragment per chunk to each of the 8 configured providers concurrently, and store chunk-aware metadata in SQLite manifest."

---

## 6. Things Codex Will Get Wrong (Watch For)

1. **Async/await mistakes** - Forgetting `.await`, blocking in async context
2. **Lifetime issues** - Especially with rusqlite Connection
3. **OAuth callback handling** - Loopback redirect URLs need exact ports
4. **Token refresh** - Codex may forget to handle expired tokens
5. **Error type conversions** - Make sure all `?` operators have proper From impls
6. **Memory bloat** - Loading one <=1GB chunk into a Vec<u8> is fine; copying it 3x isn't

**Always read what Codex generates before committing.**

---

This scaffold is your blueprint. Don't deviate without good reason.
