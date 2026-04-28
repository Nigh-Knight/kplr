# keplr v1 Feature List

**Priority levels:**
- **P0** = Must have for v1 (no exceptions)
- **P1** = Should have for v1 (drop only if time-constrained)
- **P2** = Nice to have for v1 (drop freely)
- **v1.x later** = Explicitly NOT in this version

---

## P0: Must Have

### Crypto Layer

- [ ] **AES-256-GCM encryption/decryption**
  - Encrypt arbitrary bytes
  - Random 96-bit nonce per encryption
  - Authentication tag verified on decrypt
  - Wrong key fails cleanly (no panic)
  - **Acceptance:** roundtrip test passes, wrong-key test fails

- [ ] **Argon2id key derivation**
  - Memory cost: 64 MiB
  - Time cost: 3 iterations
  - Parallelism: 4 threads
  - Output: 32 bytes
  - 16-byte random salt per file
  - **Acceptance:** same input = same output; different salt = different output

- [ ] **Shamir's Secret Sharing (4-of-8 hardcoded)**
  - Threshold is fixed at 4
  - Total shards is fixed at 8
  - 8 fragments produced
  - Any 4 fragments can reconstruct
  - 1-3 fragments alone are useless
  - **Acceptance:** reconstruct from representative 4-of-8 combinations works

- [ ] **zstd compression**
  - Level 3 (balance speed/ratio)
  - Roundtrip works
  - **Acceptance:** compress + decompress = original

- [ ] **SHA-256 hashing**
  - Used for integrity verification
  - **Acceptance:** consistent hashes, hex-encoded output

### CLI Framework

- [ ] **`keplr` binary**
  - Compiles with `cargo build --release`
  - Installs with `cargo install --path .`
  - **Acceptance:** `keplr --version` prints version

- [ ] **`keplr --help`**
  - Lists all commands
  - Shows usage examples
  - **Acceptance:** Help output is readable, includes all 5 commands

- [ ] **Subcommand parsing (clap v4 derive)**
  - `keplr init`
  - `keplr shard <file-or-dir> [more_files_or_dirs...] [--delete-after-upload]`
  - `keplr recover <id>`
  - `keplr list`
  - `keplr status`

### Configuration

- [ ] **Config file at `~/.config/keplr/config.toml`**
  - Created on `keplr init`
  - Stores: provider catalog status, fixed threshold/total, KDF params
  - **Acceptance:** init creates valid TOML; subsequent commands read it

- [ ] **Secrets directory at `~/.config/keplr/secrets/`**
  - Stores OAuth tokens (encrypted with passphrase)
  - File permissions: 0600
  - **Acceptance:** files are 0600, tokens decrypt correctly

- [ ] **Manifest DB at `~/.config/keplr/manifest.db`**
  - SQLite database
  - Schema initialized on first run
  - **Acceptance:** schema matches spec, CRUD operations work

### Manifest

- [ ] **Files table**
  - id, original_name, file_size, file_hash, chunk_count, threshold, total_shards, kdf_salt, created_at, status
  - **Acceptance:** insert + retrieve works

- [ ] **Fragments table**
  - id, file_id (FK), chunk_index, fragment_index, provider, provider_file_id, fragment_size, fragment_hash
  - **Acceptance:** join with files works

- [ ] **Insert/query operations**
  - Add file + fragments
  - Get file by id
  - Get fragments for file
  - List all active files
  - **Acceptance:** all CRUD ops work via tests

### Google Drive Provider

- [ ] **OAuth2 device flow or installed flow**
  - First-time auth opens browser
  - Stores refresh token in secrets
  - **Acceptance:** First run authenticates, second run uses stored token

- [ ] **Upload to appDataFolder**
  - File hidden from user's Drive UI
  - Returns Drive file ID
  - **Acceptance:** Upload 1MB file, file appears in app data, ID returned

- [ ] **Download by file ID**
  - Returns raw bytes
  - **Acceptance:** Download matches uploaded bytes exactly

- [ ] **Get storage quota**
  - Returns used + total bytes
  - **Acceptance:** Numbers match what Drive UI shows

### Dropbox Provider

- [ ] **OAuth2 with PKCE**
  - First-time auth opens browser
  - Token stored encrypted
  - **Acceptance:** Same as Google Drive

- [ ] **Upload to /Apps/keplr folder**
  - Auto-create folder if missing
  - Returns Dropbox file path
  - **Acceptance:** File appears in Dropbox app folder

- [ ] **Download by path**
  - Returns raw bytes
  - **Acceptance:** Roundtrip works

- [ ] **Get storage quota**
  - Returns used + total bytes
  - **Acceptance:** Matches Dropbox UI

### OneDrive Provider

- [ ] **Microsoft Graph OAuth2**
  - First-time auth via browser
  - Refresh tokens supported
  - **Acceptance:** Auth flow completes

- [ ] **Upload to /Apps/keplr folder**
  - Uses Files.ReadWrite.AppFolder permission
  - **Acceptance:** File appears in OneDrive app folder

- [ ] **Download by item ID**
  - Returns raw bytes
  - **Acceptance:** Roundtrip works

- [ ] **Get storage quota**
  - **Acceptance:** Matches OneDrive UI

### Provider Layout Model

- [ ] **Fixed provider catalog with full-bucket distribution**
  - Supported providers: `google_drive`, `dropbox`, `onedrive`, `mega`, `box`, `mediafire`, `yandex_disk`, `koofr`
  - User authenticates all 8 providers during `keplr init`
  - Every backup uploads 1 shard to each provider
  - Threshold is fixed at 4 and total shards fixed at 8
  - **Acceptance:** Init succeeds only after all 8 providers are authenticated and config reflects a fixed 4-of-8 layout

### Commands

- [ ] **`keplr init`**
  - Shows the fixed provider catalog with current connected/disconnected state
  - Lets the user choose which providers should remain connected
  - Runs provider auth flow only for newly selected providers
  - Removes saved credentials for providers the user deselects
  - Asks for master passphrase (twice for confirmation)
  - Writes config + manifest
  - **Acceptance:** `keplr init` shows provider connection state, updates saved credentials to match the final selection, and preserves the fixed 4-of-8 backup model for later sharding

- [ ] **`keplr shard <file-or-dir> [more_files_or_dirs...] [--delete-after-upload]`**
  - Accepts one or more file or directory paths in a single invocation
  - Works with shell-expanded patterns such as `*.mp4`
  - Recursively expands provided directories into files before processing begins
  - Processes files sequentially, one file at a time
  - Verifies each file size <= 10GB
  - Splits each file into sequential chunks of <= 1GB
  - Reads and processes one chunk at a time
  - Prompts for passphrase
  - Compresses each chunk with zstd
  - Derives key with Argon2id
  - Encrypts each chunk with AES-256-GCM
  - Fragments each encrypted chunk with Shamir 4-of-8
  - Uploads 1 fragment per chunk to each of the 8 providers (concurrent per chunk)
  - Records chunked fragment metadata for each successful file in manifest
  - Stores a relative path name for files discovered through a directory input so recovery can recreate nested paths by default
  - Outputs a file ID per successful file
  - If `--delete-after-upload` is set, deletes each local source file only after all chunks upload and manifest recording succeed for that file
  - Directory inputs are not deleted automatically; only successfully sharded source files are deleted
  - If a file fails at any step, that source file is not deleted
  - **Acceptance:** `keplr shard photos/ --delete-after-upload` recursively shards files under `photos/`, returns 1 file ID per successfully sharded file, and removes only the successfully sharded source files after all chunk groups succeed

- [ ] **`keplr recover <file-id>`**
  - Looks up file in manifest
  - Identifies fragment locations for every chunk
  - Downloads fragments for each chunk (any 4 of 8)
  - Verifies fragment hashes per chunk
  - Prompts for passphrase
  - Reconstructs each encrypted chunk via Shamir
  - Derives key with Argon2id
  - Decrypts each chunk with AES-256-GCM
  - Decompresses each chunk with zstd
  - Reassembles chunks in order
  - Verifies full file hash
  - Writes to disk
  - Recreates parent directories automatically when the stored backup name contains relative path components
  - **Acceptance:** Recovered multi-chunk file exactly matches original (hash check)

- [ ] **`keplr list`**
  - Queries manifest for active files
  - Displays: ID, name, size, fragment count, status
  - **Acceptance:** Shows all sharded files with correct info

- [ ] **`keplr status`**
  - Pings all 8 configured providers
  - Shows online/offline status
  - Shows used/total capacity
  - **Acceptance:** Accurate status for all 8 providers

### Error Handling

- [ ] **No panics in production code**
  - All `unwrap()` removed except in tests
  - All errors flow through `KeplrError`
  - **Acceptance:** Pass `cargo clippy -- -D clippy::unwrap_used`

- [ ] **User-facing error messages**
  - No raw Rust error formatting
  - Clear "what went wrong + what to try"
  - **Acceptance:** Provoke each error type, verify message is helpful

- [ ] **Wrong passphrase fails cleanly**
  - Detects auth failure
  - Suggests retry
  - Doesn't crash
  - **Acceptance:** Wrong passphrase → graceful error message

### File Size Limits

- [ ] **Reject files > 10GB**
  - Check before chunk processing begins
  - Process files in chunks of <= 1GB
  - Clear error message
  - **Acceptance:** 12GB file → error before any upload starts

---

## P1: Should Have

### Quality

- [ ] **Progress bars for upload/download**
  - Use `indicatif` crate
  - Show per-provider progress
  - **Acceptance:** Bars update during 100MB+ operations

- [ ] **Colored output**
  - Green checkmarks for success
  - Red X for failures
  - Yellow warnings
  - **Acceptance:** Status command output is readable and colored

- [ ] **README.md**
  - Installation instructions
  - Quick start (3 commands)
  - Config explanation
  - Known limitations
  - **Acceptance:** Friend can read README and install

### Crypto Tests

- [ ] **Encryption roundtrip test**
- [ ] **Wrong key decryption test**
- [ ] **Shamir 4-of-8 reconstruction test**
- [ ] **Below-threshold reconstruction fails test**
- [ ] **KDF determinism test**

### Provider Tests (Manual)

- [ ] **End-to-end test: 1MB file**
- [ ] **End-to-end test: 50MB file**
- [ ] **End-to-end test: 500MB file**
- [ ] **Resilience test: delete fragments from up to 4 providers, recover from the remaining 4**
- [ ] **Provider offline test: simulate by disconnecting 1-4 providers**

### Extended Provider Integrations

- [ ] **MEGA provider**
  - Authenticate and persist credentials
  - Upload/download fragment bytes
  - Report used/total capacity
  - **Acceptance:** 1MB upload/download roundtrip works through the `CloudProvider` trait

- [ ] **Box provider**
  - Authenticate and persist credentials
  - Upload/download fragment bytes
  - Report used/total capacity
  - **Acceptance:** 1MB upload/download roundtrip works through the `CloudProvider` trait

- [ ] **MediaFire provider**
  - Authenticate and persist credentials
  - Upload/download fragment bytes
  - Report used/total capacity
  - **Acceptance:** 1MB upload/download roundtrip works through the `CloudProvider` trait

- [ ] **Yandex.Disk provider**
  - Authenticate and persist credentials
  - Upload/download fragment bytes
  - Report used/total capacity
  - **Acceptance:** 1MB upload/download roundtrip works through the `CloudProvider` trait

- [ ] **Koofr provider**
  - Authenticate and persist credentials
  - Upload/download fragment bytes
  - Report used/total capacity
  - **Acceptance:** 1MB upload/download roundtrip works through the `CloudProvider` trait

---

## P2: Nice to Have

- [ ] **Verbose flag (`-v` or `--verbose`)**
- [ ] **JSON output mode for `list` and `status`**
- [ ] **Custom config file location (`--config`)**
- [ ] **Skip compression flag (`--no-compress`)**
- [ ] **Custom output path for `recover` (`-o`)**
- [ ] **Confirmation prompts for destructive ops**
- [ ] **Better OAuth error messages**

---

## v1.x Later: Explicitly NOT Now

❌ Standalone `keplr delete <file-id>` command  
❌ `keplr export-manifest` command  
❌ `keplr config add/remove <provider>` commands  
❌ S3-compatible providers  
❌ Arbitrary provider plugins outside the fixed catalog  
❌ Streaming pipeline for files > 10GB  
❌ Passphrase caching (15 min timeout)  
❌ OS keychain integration  
❌ File versioning  
❌ Scheduled backups  
❌ GUI (Tauri or otherwise)  
❌ Mobile app  
❌ Web interface  
❌ Friend pools / P2P  
❌ Team features  
❌ Email notifications  
❌ Cloud sync of manifest  
❌ Windows support  

**If you start building any of these, STOP. They're not in the v1 spec.**

---

## Definition of "Done"

**v1 ships when:**

```
✓ All P0 features work
✓ At least 80% of P1 features work
✓ End-to-end test with 50MB file passes
✓ Resilience test passes (recover with 1 provider down)
✓ README is written
✓ Code is committed and tagged for the v1 release
✓ You used it yourself for at least 1 real backup
```

**Stretch goals (don't block ship):**
- All P1 features done
- Some P2 features done
- All tests automated

---

## What "Not Done" Looks Like (And It's Okay)

- Clippy warnings remaining
- Some functions undocumented
- Code could be cleaner
- Error messages could be friendlier
- README could be more comprehensive
- No CI/CD set up
- No automated integration tests

**These are later-version problems. Ship first, polish later.**

---

## Tracking Progress

**Friday night:** OAuth setup ✅/❌  
**Saturday noon:** Crypto layer done ✅/❌  
**Saturday 6pm:** First provider working ✅/❌  
**Saturday 11pm:** Two providers working ✅/❌  
**Sunday noon:** Three providers working ✅/❌  
**Sunday 6pm:** End-to-end test passes ✅/❌  
**Sunday 9pm:** Tagged v1 ✅/❌  

If any milestone is missed, refer to WEEKEND_PRD.md "Stop Conditions" section.
