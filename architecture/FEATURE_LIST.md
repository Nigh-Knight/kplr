# keplr v0.1.0 Feature List

**Priority levels:**
- **P0** = Must have for v0.1.0 (no exceptions)
- **P1** = Should have for v0.1.0 (drop only if time-constrained)
- **P2** = Nice to have for v0.1.0 (drop freely)
- **v0.2.0** = Explicitly NOT in this version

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

- [ ] **Shamir's Secret Sharing (2-of-3 default)**
  - Configurable threshold and total
  - 3 fragments produced
  - Any 2 fragments can reconstruct
  - 1 fragment alone is useless
  - **Acceptance:** reconstruct from any 2-of-3 combination works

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
  - `keplr shard <file>`
  - `keplr recover <id>`
  - `keplr list`
  - `keplr status`

### Configuration

- [ ] **Config file at `~/.config/keplr/config.toml`**
  - Created on `keplr init`
  - Stores: providers list, default threshold/total, KDF params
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
  - id, original_name, file_size, file_hash, threshold, total_shards, kdf_salt, created_at, status
  - **Acceptance:** insert + retrieve works

- [ ] **Fragments table**
  - id, file_id (FK), fragment_index, provider, provider_file_id, fragment_size, fragment_hash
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

### Commands

- [ ] **`keplr init`**
  - Prompts for which providers to authenticate
  - Runs OAuth flow for each
  - Asks for master passphrase (twice for confirmation)
  - Writes config + manifest
  - **Acceptance:** Fresh install → init → all 3 providers authenticated

- [ ] **`keplr shard <file>`**
  - Verifies file size <= 1GB
  - Reads file
  - Prompts for passphrase
  - Compresses with zstd
  - Derives key with Argon2id
  - Encrypts with AES-256-GCM
  - Fragments with Shamir 2-of-3
  - Uploads 1 fragment to each provider (concurrent)
  - Records in manifest
  - Outputs file ID
  - **Acceptance:** 50MB file → upload completes → file ID returned → files visible in each provider

- [ ] **`keplr recover <file-id>`**
  - Looks up file in manifest
  - Identifies fragment locations
  - Downloads fragments (any 2 of 3)
  - Verifies fragment hashes
  - Prompts for passphrase
  - Reconstructs encrypted blob via Shamir
  - Derives key with Argon2id
  - Decrypts with AES-256-GCM
  - Decompresses with zstd
  - Verifies file hash
  - Writes to disk
  - **Acceptance:** Recovered file exactly matches original (hash check)

- [ ] **`keplr list`**
  - Queries manifest for active files
  - Displays: ID, name, size, fragment count, status
  - **Acceptance:** Shows all sharded files with correct info

- [ ] **`keplr status`**
  - Pings each configured provider
  - Shows online/offline status
  - Shows used/total capacity
  - **Acceptance:** Accurate status for all 3 providers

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

- [ ] **Reject files > 1GB**
  - Check before reading
  - Clear error message
  - **Acceptance:** 2GB file → error before any upload starts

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
- [ ] **Shamir 2-of-3 reconstruction test**
- [ ] **Below-threshold reconstruction fails test**
- [ ] **KDF determinism test**

### Provider Tests (Manual)

- [ ] **End-to-end test: 1MB file**
- [ ] **End-to-end test: 50MB file**
- [ ] **End-to-end test: 500MB file**
- [ ] **Resilience test: delete fragment from 1 provider, recover from other 2**
- [ ] **Provider offline test: simulate by disconnecting network from 1 provider**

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

## v0.2.0: Explicitly NOT Now

❌ `keplr delete <file-id>` command  
❌ `keplr export-manifest` command  
❌ `keplr config add/remove <provider>` commands  
❌ MEGA provider  
❌ S3-compatible providers  
❌ Streaming for files > 1GB  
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

**If you start building any of these, STOP. They're not v0.1.0.**

---

## Definition of "Done"

**v0.1.0 ships when:**

```
✓ All P0 features work
✓ At least 80% of P1 features work
✓ End-to-end test with 50MB file passes
✓ Resilience test passes (recover with 1 provider down)
✓ README is written
✓ Code is committed and tagged v0.1.0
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

**These are v0.2.0 problems. Ship first, polish later.**

---

## Tracking Progress

**Friday night:** OAuth setup ✅/❌  
**Saturday noon:** Crypto layer done ✅/❌  
**Saturday 6pm:** First provider working ✅/❌  
**Saturday 11pm:** Two providers working ✅/❌  
**Sunday noon:** Three providers working ✅/❌  
**Sunday 6pm:** End-to-end test passes ✅/❌  
**Sunday 9pm:** Tagged v0.1.0 ✅/❌  

If any milestone is missed, refer to WEEKEND_PRD.md "Stop Conditions" section.
