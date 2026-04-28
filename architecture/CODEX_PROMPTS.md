# Codex Prompts for keplr v1

**How to use this:** Each section is a ready-to-copy prompt for Codex / Claude Code. Use them in order. Each prompt assumes prior modules are complete.

---

## Prompt 0: Project Setup

```
Set up a new Rust project called "keplr". The project specs are:

- Binary name: keplr
- Edition: 2021
- License: MIT
- Description: Encrypted distributed backup using Shamir's Secret Sharing

Create the folder structure:
keplr/
├── Cargo.toml
├── .gitignore
├── README.md (just the title and one-line description for now)
├── src/
│   ├── main.rs
│   ├── lib.rs
│   ├── error.rs
│   ├── cli/mod.rs
│   ├── cli/commands/{mod.rs, init.rs, shard.rs, recover.rs, list.rs, status.rs}
│   ├── crypto/{mod.rs, encryption.rs, compression.rs, fragmentation.rs, hashing.rs, key_derivation.rs}
│   ├── storage/{mod.rs, manifest.rs, config.rs, secrets.rs}
│   ├── providers/{mod.rs, trait_def.rs, google_drive.rs, dropbox.rs, onedrive.rs, mega.rs, box.rs, mediafire.rs, yandex_disk.rs, koofr.rs}
│   └── models/{mod.rs, file_entry.rs, fragment.rs}
└── tests/

Add these dependencies to Cargo.toml:
- clap 4.4 with derive feature
- tokio 1.35 with full features
- async-trait 0.1
- aes-gcm 0.10
- argon2 0.5
- sharks 0.5
- sha2 0.10
- rand 0.8
- zstd 0.13
- serde 1.0 with derive
- serde_json 1.0
- toml 0.8
- base64 0.21
- rusqlite 0.31 with bundled feature
- reqwest 0.11 with json, multipart, stream
- oauth2 4.4
- url 2.5
- chrono 0.4 with serde
- uuid 1.6 with v4 and serde
- anyhow 1.0
- thiserror 1.0
- dirs 5.0
- shellexpand 3.1
- tracing 0.1
- tracing-subscriber 0.3
- indicatif 0.17
- colored 2.1
- dialoguer 0.11
- hex 0.4

Make all module files compile (empty pub fn placeholders are fine).
Verify `cargo build` succeeds.
```

---

## Prompt 1: Error Type

```
Create src/error.rs with a KeplrError enum using thiserror.

Variants needed:
- Crypto(String) - "Crypto error: {0}"
- Provider { provider: String, message: String } - "Provider error ({provider}): {message}"
- Storage(String) - "Storage error: {0}"
- Config(String) - "Config error: {0}"
- File(#[from] std::io::Error) - "File error: {0}"
- InsufficientFragments { have: usize, need: usize } - "Insufficient fragments: have {have}, need {need}"
- FileTooLarge { size: u64, max: u64 } - "File too large: {size} bytes (max: {max} bytes)"
- AuthFailed { provider: String } - "Authentication failed for {provider}"
- NotFound(String) - "File not found: {0}"
- Other(#[from] anyhow::Error) - "Other: {0}"

Also export a Result type alias: pub type Result<T> = std::result::Result<T, KeplrError>;

Add to lib.rs: pub mod error;
```

---

## Prompt 2: Crypto - Encryption

```
Implement src/crypto/encryption.rs - AES-256-GCM wrapper.

Requirements:
- Cipher struct with key: [u8; 32]
- new(key: [u8; 32]) -> Self
- encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>>
  - Generate random 12-byte nonce
  - Format: nonce (12 bytes) || ciphertext || tag (16 bytes)
- decrypt(&self, data: &[u8]) -> Result<Vec<u8>>
  - Extract nonce from first 12 bytes
  - Verify length >= 12 + 16
  - Return plaintext or error

Use the aes-gcm crate. Use rand::RngCore for nonce generation.
Errors should be KeplrError::Crypto(String).

Include unit tests:
1. Encrypt + decrypt roundtrip works
2. Wrong key fails decryption
3. Tampered ciphertext fails decryption
4. Empty plaintext works
5. Large plaintext (1MB) works

Add to crypto/mod.rs: pub mod encryption;
```

---

## Prompt 3: Crypto - Key Derivation

```
Implement src/crypto/key_derivation.rs - Argon2id KDF.

Requirements:
- Function: derive_key(passphrase: &str, salt: &[u8; 16]) -> Result<[u8; 32]>
- Use Argon2id, version 0x13
- Parameters: m_cost=65536 (64 MiB), t_cost=3, p_cost=4, output=32 bytes
- Function: generate_salt() -> [u8; 16] using rand::RngCore

Errors should be KeplrError::Crypto(String).

Include unit tests:
1. Same passphrase + salt → same key
2. Different salts → different keys
3. Different passphrases → different keys
4. Salt generation produces 16 bytes
5. Salt generation is random (two calls produce different salts)

Add to crypto/mod.rs: pub mod key_derivation;
```

---

## Prompt 4: Crypto - Fragmentation

```
Implement src/crypto/fragmentation.rs - Shamir's Secret Sharing using `sharks` crate.

Requirements:
- Fragmenter struct with threshold: u8, total_shards: u8
- new(threshold: u8, total_shards: u8) -> Result<Self>
  - Validate threshold >= 2
  - Validate threshold <= total_shards
- fragment(&self, data: &[u8]) -> Result<Vec<Vec<u8>>>
  - Returns total_shards fragments
  - Each fragment is a serialized Share (use Vec::from(&share))
- reconstruct(&self, fragments: &[Vec<u8>]) -> Result<Vec<u8>>
  - Verify count >= threshold (else KeplrError::InsufficientFragments)
  - Convert each Vec<u8> to Share via Share::try_from
  - Use sharks.recover() to reconstruct

Use the sharks crate.

Include unit tests:
1. 4-of-8 fragmentation produces 8 fragments
2. Reconstruct from representative 4-of-8 combinations works
3. Below threshold (3 fragments) returns InsufficientFragments error
4. Invalid threshold (0, 1, > total) returns Crypto error
5. Roundtrip with binary data (random bytes) works

Add to crypto/mod.rs: pub mod fragmentation;
```

---

## Prompt 5: Crypto - Compression and Hashing

```
Implement two simple modules:

src/crypto/compression.rs:
- pub fn compress(data: &[u8]) -> Result<Vec<u8>>
  - Use zstd::encode_all with level 3
- pub fn decompress(data: &[u8]) -> Result<Vec<u8>>
  - Use zstd::decode_all
- Errors: KeplrError::Crypto

Tests:
1. Compress + decompress = original
2. Compressed is usually smaller for repetitive data

src/crypto/hashing.rs:
- pub fn hash(data: &[u8]) -> String
  - Use sha2::Sha256
  - Return hex-encoded string

Tests:
1. Same input = same hash
2. Different input = different hash
3. Hash length is 64 chars (SHA-256 hex)

Add to crypto/mod.rs:
pub mod compression;
pub mod hashing;
```

---

## Prompt 6: Models

```
Implement src/models/file_entry.rs:

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileEntry {
    pub id: String,
    pub original_name: String,
    pub file_size: u64,
    pub file_hash: String,
    pub threshold: u8,
    pub total_shards: u8,
    pub kdf_salt: String,  // base64 encoded
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub status: FileStatus,
}

pub enum FileStatus { Active, Deleted }

Helper: FileEntry::new() -> Self that generates UUID and sets created_at to now.

Implement src/models/fragment.rs:

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fragment {
    pub id: String,
    pub file_id: String,
    pub fragment_index: u8,
    pub provider: String,
    pub provider_file_id: String,
    pub fragment_size: u64,
    pub fragment_hash: String,
}

Add to models/mod.rs:
pub mod file_entry;
pub mod fragment;
pub use file_entry::*;
pub use fragment::*;
```

---

## Prompt 7: Manifest

```
Implement src/storage/manifest.rs - SQLite-backed manifest.

Requirements:
- pub struct Manifest { conn: rusqlite::Connection }
- pub fn open(path: &Path) -> Result<Self>
  - Opens SQLite DB at path (creates if missing)
  - Calls init_schema()
- fn init_schema(&self) -> Result<()>
  - Creates files table with columns: id PK, original_name, file_size, file_hash, threshold, total_shards, kdf_salt, created_at, status
  - Creates fragments table with columns: id PK, file_id FK, fragment_index, provider, provider_file_id, fragment_size, fragment_hash
  - Creates index on fragments(file_id)
- pub fn add_file(&self, file: &FileEntry) -> Result<()>
- pub fn add_fragment(&self, fragment: &Fragment) -> Result<()>
- pub fn get_file(&self, id: &str) -> Result<FileEntry>
  - Returns NotFound error if missing
- pub fn get_fragments(&self, file_id: &str) -> Result<Vec<Fragment>>
- pub fn list_files(&self) -> Result<Vec<FileEntry>>
  - Returns only status='active' files

Use rusqlite. Errors are KeplrError::Storage.

Tests using tempfile crate:
1. Open creates DB and schema
2. Add and retrieve file
3. Add and retrieve fragments
4. List returns only active files
5. Get non-existent file returns NotFound error

Add to storage/mod.rs: pub mod manifest;
```

---

## Prompt 8: Config

```
Implement src/storage/config.rs - TOML configuration management.

#[derive(Debug, Serialize, Deserialize)]
pub struct Config {
    pub version: String,           // "0.1.0"
    pub providers: Vec<String>,    // authenticated provider IDs
    pub default_threshold: u8,     // 4
    pub default_total_shards: u8,  // 8
    pub max_file_size: u64,        // 10_737_418_240 (10 GB logical file size)
    pub chunk_size: u64,           // 1_073_741_824 (1 GB per chunk)
}

impl Config {
    pub fn default() -> Self
    pub fn load(path: &Path) -> Result<Self>
        // Returns default if file doesn't exist
    pub fn save(&self, path: &Path) -> Result<()>
}

pub fn config_dir() -> Result<PathBuf>
    // Returns ~/.config/keplr/, creates if missing

pub fn config_file_path() -> Result<PathBuf>
    // Returns ~/.config/keplr/config.toml

pub fn manifest_path() -> Result<PathBuf>
    // Returns ~/.config/keplr/manifest.db

Use the dirs crate for cross-platform home directory.

Tests:
1. Default config has expected values
2. Save then load gives same config
3. Load missing file returns default

Add to storage/mod.rs: pub mod config;
```

---

## Prompt 9: Provider Trait

```
Implement src/providers/trait_def.rs - The CloudProvider trait.

use async_trait::async_trait;

#[async_trait]
pub trait CloudProvider: Send + Sync {
    fn name(&self) -> &str;
    async fn upload(&self, file_name: &str, data: &[u8]) -> Result<String>;
    async fn download(&self, file_id: &str) -> Result<Vec<u8>>;
    async fn quota(&self) -> Result<Quota>;
    async fn ping(&self) -> Result<bool>;
}

#[derive(Debug, Clone)]
pub struct Quota {
    pub used_bytes: u64,
    pub total_bytes: u64,
}

Add to providers/mod.rs:
pub mod trait_def;
pub use trait_def::*;
```

---

## Prompt 10: Google Drive Provider

```
Implement src/providers/google_drive.rs.

Requirements:
- Use the oauth2 crate for the OAuth2 installed application flow
- Use reqwest for HTTP calls to Google Drive REST API v3
- Store refresh token in ~/.config/keplr/secrets/google.json
- Upload files to appDataFolder (Drive's hidden app-specific folder)
- API base: https://www.googleapis.com/drive/v3
- Upload endpoint: https://www.googleapis.com/upload/drive/v3/files?uploadType=multipart

Provider URLs:
- Auth URL: https://accounts.google.com/o/oauth2/auth
- Token URL: https://oauth2.googleapis.com/token
- Scope needed: https://www.googleapis.com/auth/drive.appdata

GoogleDriveProvider struct:
- access_token: String (refresh as needed)
- refresh_token: String
- client_id: String
- client_secret: String
- http_client: reqwest::Client

Methods:
- pub async fn new() -> Result<Self>
  - Loads credentials from ~/.config/keplr/secrets/google.json
  - Refreshes access token if needed
- pub async fn authenticate() -> Result<Self>
  - Runs OAuth flow: opens browser, listens on localhost for callback
  - Saves refresh token

Implement CloudProvider trait:
- name(): "google_drive"
- upload: multipart upload with metadata { name, parents: ["appDataFolder"] }
- download: GET /files/{id}?alt=media
- quota: GET /about?fields=storageQuota
- ping: simple GET to /about

Handle 401 errors by refreshing token and retrying once.

Don't worry about elegant code - just make it work.
```

---

## Prompt 11: Dropbox Provider

```
Implement src/providers/dropbox.rs.

Use Dropbox API v2 (https://api.dropboxapi.com/2/) and Dropbox Content API (https://content.dropboxapi.com/2/).

OAuth2 with PKCE:
- Auth URL: https://www.dropbox.com/oauth2/authorize
- Token URL: https://api.dropboxapi.com/oauth2/token
- Token type: short-lived with refresh tokens
- App folder permission required (chosen at app creation)

DropboxProvider:
- access_token, refresh_token, app_key, app_secret
- new() loads from ~/.config/keplr/secrets/dropbox.json
- authenticate() runs OAuth flow

Implement CloudProvider:
- upload: POST to https://content.dropboxapi.com/2/files/upload
  - Header: Dropbox-API-Arg: {"path": "/{name}", "mode": "add", "autorename": true}
  - Header: Content-Type: application/octet-stream
  - Body: raw bytes
  - Returns file path (use as file_id)
- download: POST to https://content.dropboxapi.com/2/files/download
  - Header: Dropbox-API-Arg: {"path": "{file_id}"}
  - Returns body bytes
- quota: POST https://api.dropboxapi.com/2/users/get_space_usage
- ping: POST https://api.dropboxapi.com/2/check/user with body {"query": "ping"}

Handle token expiry (refresh and retry).
```

---

## Prompt 12: OneDrive Provider

```
Implement src/providers/onedrive.rs.

Use Microsoft Graph API v1.0 (https://graph.microsoft.com/v1.0).

OAuth2:
- Auth URL: https://login.microsoftonline.com/common/oauth2/v2.0/authorize
- Token URL: https://login.microsoftonline.com/common/oauth2/v2.0/token
- Scope: Files.ReadWrite.AppFolder offline_access

OneDriveProvider:
- access_token, refresh_token, client_id (Application ID)
- App folder is at /drive/special/approot

Implement CloudProvider:
- upload (small files, <4MB): PUT https://graph.microsoft.com/v1.0/drive/special/approot:/{name}:/content
- upload (large files, >4MB): use upload session via /drive/special/approot:/{name}:/createUploadSession
- download: GET https://graph.microsoft.com/v1.0/drive/items/{id}/content
- quota: GET https://graph.microsoft.com/v1.0/drive (use quota field)
- ping: GET https://graph.microsoft.com/v1.0/me

For files <4MB, simple PUT works. For larger, need upload session with chunked uploads (320 KiB multiples).

Since logical files may be up to 10GB but each processed chunk is capped at 1GB, implement upload session for chunk uploads >4MB.
```

---

## Prompt 12A: Extended Provider Modules

```
Implement these additional provider modules:
- src/providers/mega.rs
- src/providers/box.rs
- src/providers/mediafire.rs
- src/providers/yandex_disk.rs
- src/providers/koofr.rs

Requirements for each:
- Implement the CloudProvider trait
- Persist credentials in ~/.config/keplr/secrets/
- Support upload, download, quota, and ping
- Return provider IDs using these names:
  - "mega"
  - "box"
  - "mediafire"
  - "yandex_disk"
  - "koofr"

Keep the provider catalog fixed to:
["google_drive", "dropbox", "onedrive", "mega", "box", "mediafire", "yandex_disk", "koofr"]

Do not invent a generic provider plugin system. Just implement the scoped modules.
```

---

## Prompt 13: Init Command

```
Implement src/cli/commands/init.rs.

Flow:
1. Check if config already exists. If so, ask "Reinitialize? This will not delete existing backups." Y/N
2. Print welcome message
3. Show the fixed provider catalog with connected/disconnected state:
   [google_drive, dropbox, onedrive, mega, box, mediafire, yandex_disk, koofr]
4. Let the user toggle providers with a multi-select UI
5. For each newly selected provider:
   a. Print "Authenticating with {provider}..."
   b. Call Provider::authenticate() which opens browser
   c. On success: print "✓ {provider} authenticated"
6. For each deselected provider, remove its saved credentials
6. Prompt for master passphrase using dialoguer (with confirmation)
   - Validate: at least 12 chars
   - Show strength indicator
7. Save config with authenticated providers list
8. Initialize manifest DB
9. Print summary:
   - Providers configured
   - Default sharding: 4-of-8 across all providers
   - Config location: ~/.config/keplr/
10. Print next steps:
   "Try: keplr shard <yourfile-or-directory>"
11. If fewer than 8 providers are connected, print a warning that sharding still requires the full fixed provider catalog.
```

---

## Prompt 14: Shard Command

```
Implement src/cli/commands/shard.rs.

Signature:
pub async fn run(files: Vec<PathBuf>, threshold: u8, total_shards: u8, delete_after_upload: bool) -> anyhow::Result<()>

Flow:
1. Verify at least one file path was provided
2. Prompt for passphrase once for the whole invocation
3. Load config to get providers list
4. Verify providers.len() == total_shards (error if not all providers are configured)
5. Expand any provided directory inputs recursively into files before sharding begins
6. For each file, sequentially:
   - Verify the path exists and is a file
   - Get file size; if > 10GB, return FileTooLarge error for that file
   - Compute full file hash (SHA-256)
   - Split the file into sequential chunks of <= 1GB
   - For each chunk, in order:
       - Print "Reading chunk {chunk_index} of {filename}..."
       - Read the chunk into Vec<u8>
       - Print "Compressing..."
       - Compress with zstd (level 3)
       - Print compression ratio
       - Generate KDF salt (16 random bytes) once per file
       - Print "Deriving key..."
       - Derive key with Argon2id (this takes ~1 second)
       - Print "Encrypting..."
       - Encrypt the chunk with AES-256-GCM (returns nonce || ciphertext)
       - Print "Fragmenting..."
       - Fragment the encrypted chunk with Shamir threshold-of-total
       - Verify fragments.len() == total_shards
       - Create indicatif MultiProgress with progress bar per provider
       - Concurrent uploads to all 8 providers with tokio::join! or futures::join_all
       - As each upload completes:
           - Compute fragment hash
           - Insert Fragment row in manifest with chunk_index
   - After all chunk uploads succeed:
       - Insert or finalize FileEntry in manifest with chunk_count
       - If delete_after_upload is true, delete the local source file
   - Print summary:
       - File ID (UUID)
       - Each fragment location
       - "To recover: keplr recover {file_id}"
6. Continue to later files if an earlier file fails, but do not delete failed files
7. Return an error at the end if any file in the batch failed

Error handling:
- If any provider upload fails, attempt to delete already-uploaded fragments (cleanup)
- Don't insert FileEntry if not all fragments succeeded
- Don't delete the local source file unless upload and manifest write both succeed
- Show clear error message
```

---

## Prompt 15: Recover Command

```
Implement src/cli/commands/recover.rs.

Signature:
pub async fn run(file_id: String, output: Option<PathBuf>) -> anyhow::Result<()>

Flow:
1. Open manifest
2. Get FileEntry for file_id (NotFound if missing)
3. Get all Fragment entries for file_id
4. Print "Recovering {original_name}..."
5. Determine output path:
   - If --output given, use it
   - Else use ./{original_name}
6. Confirm overwrite if file exists at output path
7. Prompt for passphrase
8. Print "Downloading fragments..."
9. Group fragments by chunk_index
10. For each chunk in order:
    - Try to download chunk fragments concurrently (one per provider)
    - Need at least file.threshold successful downloads for that chunk
    - As each download completes:
        - Verify hash matches manifest
        - On hash mismatch: log warning, treat as failed
    - If fewer than threshold succeed for a chunk: error "Insufficient fragments available"
    - Print "Reconstructing chunk..."
    - Use Fragmenter::new(threshold, total) and reconstruct from any threshold fragments
    - Print "Decrypting chunk..."
    - Derive key from passphrase + manifest's stored salt
    - Decrypt with AES-256-GCM
    - On decrypt failure: "Wrong passphrase or corrupted data"
    - Print "Decompressing chunk..."
    - Decompress with zstd
11. Reassemble chunks in order
12. Verify reconstructed file hash matches FileEntry.file_hash
13. On hash mismatch: error "File integrity check failed"
14. Write to output path
15. Print "✓ Recovered to {output_path}"

Show progress bar during download phase.
```

---

## Prompt 16: List Command

```
Implement src/cli/commands/list.rs.

Signature:
pub async fn run() -> anyhow::Result<()>

Flow:
1. Open manifest
2. Call list_files()
3. If empty:
   - Print "No backups yet. Try: keplr shard <file> [more_files...]"
   - Return
4. Print table:
   | File ID  | Name        | Size  | Fragments | Created    |
   |----------|-------------|-------|-----------|------------|
   | abc123.. | photos.zip  | 2.3GB | 8/8       | 2026-01-19 |

For each file:
- Get fragments
- Show short ID (first 8 chars)
- Format size human-readable (B, KB, MB, GB)
- Show fragment_count/total_shards
- Show created_at as date only

Use colored output:
- Green if all fragments present
- Yellow if degraded (less than total but >= threshold)
- Red if unrecoverable (less than threshold)
```

---

## Prompt 17: Status Command

```
Implement src/cli/commands/status.rs.

Signature:
pub async fn run() -> anyhow::Result<()>

Flow:
1. Load config
2. For each authenticated provider:
   - Initialize provider (load secrets)
   - Call ping() to check online
   - Call quota() to get usage
   - Count fragments stored (query manifest)
3. Display table:
   | Provider     | Active | Status | Used     | Capacity | Fragments |
   |--------------|--------|--------|----------|----------|-----------|
   | google_drive | yes    | ✓ OK   | 3.2 GB   | 15 GB    | 8         |
   | mega         | no     | ✓ OK   | 1.1 GB   | 20 GB    | 0         |
   | koofr        | yes    | ✗ Down | -        | -        | 6         |

4. Show warnings:
   - If any provider hits >80% capacity: yellow warning
   - If any provider down: red warning + "Run: keplr init to re-authenticate"

Use indicatif spinner during checks (each provider check is async).
```

---

## Prompt 18: README

```
Generate a README.md for the keplr project.

Sections:
1. Title + tagline ("Encrypted distributed backup using Shamir's Secret Sharing")
2. What is keplr (3-4 sentences explaining the concept)
3. Status: "Pre-alpha v1 spec - personal use only, breaking changes expected"
4. Installation:
   - From source: cargo install --path .
   - Requirements: Rust 1.75+, Linux/macOS
5. Quick start:
   ```
   keplr init
   keplr shard ~/important.pdf
   keplr list
   keplr recover <file-id>
   ```
6. How it works (brief):
   - Files compressed with zstd
   - Encrypted with AES-256-GCM
   - Key derived from passphrase via Argon2id
   - Split with Shamir's Secret Sharing (4-of-8)
   - Every backup uses Google Drive, Dropbox, OneDrive, MEGA, Box, MediaFire, Yandex.Disk, and Koofr
   - SQLite manifest tracks fragments locally
7. Limitations:
   - 10GB max logical file size
   - 1GB max per chunk
   - 8 providers required for the full backup layout
   - CLI only (no GUI)
   - Linux/macOS only
8. Configuration:
   - Config: ~/.config/keplr/config.toml
   - Manifest: ~/.config/keplr/manifest.db
   - Secrets: ~/.config/keplr/secrets/
9. Roadmap (link to FEATURE_LIST.md or inline):
   - later: standalone delete + export-manifest commands, streaming
   - v0.3.0: GUI, mobile app, scheduling
10. License: MIT
```

---

## Prompt 19: Bug Hunt

```
Review the keplr codebase for these issues:

1. Any unwrap() calls outside of tests? Replace with proper error handling.
2. Any panics in production code? Replace with returned errors.
3. Any token refresh logic missing? Each provider should refresh on 401.
4. Any hardcoded paths? Should use dirs crate.
5. Any synchronous I/O in async functions? Use tokio::fs instead.
6. Any places where the file is loaded into memory more than once?
7. Any cleartext secrets in logs?
8. Any database connections not properly closed?

Fix each issue you find.
```

---

## How to Use These Prompts

**Order matters.** Do them in sequence. Don't skip.

**Verify each step.** Before moving to the next prompt:
- Run `cargo build` (must succeed)
- Run `cargo test` (must pass for that module)
- Run `cargo clippy` (warnings ok, errors not)

**If a prompt fails:**
- Read what Codex generated
- Identify the specific issue
- Re-prompt with: "The following code has [X] issue. Fix it: [paste code]"

**If you fall behind schedule:**
- Skip Prompt 12A (extended providers) for the reduced fallback release
- Ship with just Google Drive
- Add the missing provider work in the next version

**Don't add features Codex suggests** unless they're in PROJECT_SCAFFOLD.md or FEATURE_LIST.md.

Codex will often suggest: "I also added a delete function!" 

NO. Delete it. Stay scope-locked.
