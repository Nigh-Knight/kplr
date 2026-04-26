# keplr v1 Weekend PRD

**Project:** keplr - Encrypted distributed backup CLI  
**Version:** v0.1.0 (MVP)  
**Timeline:** This weekend (Sat-Sun, ~24 hours focused work)  
**Status:** Pre-build, scope locked  

---

## 1. Locked Scope (Do Not Change)

### What ships in v0.1.0

**Binary:** `keplr` (one CLI tool)  
**Platform:** Linux + macOS (skip Windows)  
**Config location:** `~/.config/keplr/`  

**Providers (3):**
- Google Drive (15 GB free, OAuth2)
- Dropbox (2 GB free, OAuth2)
- OneDrive (5 GB free, OAuth2)

**Commands (5):**
1. `keplr init` - First-time setup
2. `keplr shard <file>` - Encrypt + distribute
3. `keplr recover <file-id>` - Reconstruct
4. `keplr list` - Show backups
5. `keplr status` - Provider health

**Cryptography:**
- AES-256-GCM (encryption)
- Argon2id (key derivation)
- Shamir's Secret Sharing (2-of-3 default)
- SHA-256 (integrity verification)

**File handling:**
- 1GB max file size
- In-memory processing (no streaming yet)
- zstd compression before encryption

**Manifest:**
- SQLite database at `~/.config/keplr/manifest.db`
- Tracks files, fragments, providers

---

### What's OUT of v0.1.0 (DO NOT BUILD)

❌ `delete` command (v0.2.0)  
❌ `export-manifest` command (v0.2.0)  
❌ `config` subcommands (manual edit for now)  
❌ MEGA support (v0.2.0)  
❌ Streaming for files >1GB (v0.2.0)  
❌ Passphrase caching (v0.2.0)  
❌ OS keychain integration (v0.3.0)  
❌ Versioning (v0.3.0)  
❌ GUI (v0.5.0)  
❌ Mobile (v0.6.0)  
❌ Friend pools (never until 1000+ users)  
❌ Tests for everything (P0 tests only)  
❌ Polish (UX comes after it works)  
❌ Documentation beyond README (v0.2.0)  

**If you find yourself adding any of these, STOP. Move it to a v0.2.0 backlog file.**

---

## 2. Acceptance Criteria

**v0.1.0 ships when ALL of these work:**

```bash
# Setup
$ keplr init
✓ Authenticates with Google Drive, Dropbox, OneDrive
✓ Creates ~/.config/keplr/config.toml
✓ Creates ~/.config/keplr/manifest.db
✓ Sets up master passphrase

# Backup
$ keplr shard test.pdf
✓ Compresses test.pdf
✓ Encrypts with AES-256-GCM
✓ Splits into 3 fragments (Shamir 2-of-3)
✓ Uploads 1 fragment to each provider
✓ Stores manifest entry
✓ Returns file-id

# List
$ keplr list
✓ Shows all backed-up files
✓ Shows file ID, name, size, status

# Recover
$ keplr recover <file-id>
✓ Downloads 2 fragments (any 2 of 3 providers)
✓ Reconstructs encrypted blob
✓ Decrypts with passphrase
✓ Decompresses
✓ Verifies hash
✓ Writes file to disk

# Resilience test
$ # Manually delete fragment from Dropbox
$ keplr recover <file-id>
✓ Detects Dropbox fragment missing
✓ Recovers from Google Drive + OneDrive fragments
✓ File matches original (hash check passes)

# Status
$ keplr status
✓ Shows each provider with online/offline status
✓ Shows used/total capacity
```

**If all 6 of these work end-to-end with a real 50MB test file, you ship.**

---

## 3. Hour-by-Hour Weekend Plan

### Saturday: Foundation + Crypto + 2 Providers

**Total: 12 hours focused work**

#### Hour 0-1: Setup (1 hour)
- [ ] Create private GitHub repo: `keplr`
- [ ] `cargo new keplr`
- [ ] Add core dependencies (see PROJECT_SCAFFOLD.md)
- [ ] Set up folder structure
- [ ] First commit: "Initial scaffolding"
- [ ] Set up Codex/Claude Code in the repo

#### Hour 1-4: Crypto Layer (3 hours)
- [ ] `crypto/encryption.rs` - AES-256-GCM wrapper
- [ ] `crypto/key_derivation.rs` - Argon2id
- [ ] `crypto/fragmentation.rs` - Shamir's Secret Sharing (sharks crate)
- [ ] `crypto/compression.rs` - zstd wrapper
- [ ] `crypto/hashing.rs` - SHA-256
- [ ] Unit tests for each module
- [ ] Commit: "Crypto layer complete"

**Saturday Hour 4 Checkpoint:** All crypto unit tests pass. If not, drop OneDrive from scope NOW.

#### Hour 4-5: Manifest + Config (1 hour)
- [ ] `storage/manifest.rs` - SQLite schema + CRUD
- [ ] `storage/config.rs` - TOML parsing
- [ ] Test manifest CRUD locally
- [ ] Commit: "Manifest + config done"

#### Hour 5-6: CLI Skeleton (1 hour)
- [ ] `cli/mod.rs` - clap v4 setup
- [ ] Stubs for all 5 commands (return "not implemented")
- [ ] `keplr --help` works
- [ ] Commit: "CLI scaffolding"

#### Hour 6-9: Google Drive Integration (3 hours)
- [ ] Set up Google Cloud project, get OAuth credentials
- [ ] `providers/google_drive.rs`
- [ ] OAuth2 flow (use `oauth2` crate)
- [ ] Upload to appDataFolder
- [ ] Download by file ID
- [ ] Get storage quota
- [ ] Test: upload a 10MB file, download it back
- [ ] Commit: "Google Drive working"

**Saturday Hour 9 Checkpoint:** Can upload/download a file via Google Drive. If not, see Fallback Plan.

#### Hour 9-12: Dropbox Integration (3 hours)
- [ ] Set up Dropbox app, get OAuth credentials
- [ ] `providers/dropbox.rs`
- [ ] OAuth2 flow
- [ ] Upload to app folder
- [ ] Download by path
- [ ] Get storage quota
- [ ] Test: upload/download cycle works
- [ ] Commit: "Dropbox working"

**Saturday Night Stop Condition:** Two providers must work end-to-end. If only one works, sleep on it. Do NOT push to 1am trying to fix Dropbox—you'll burn out.

---

### Sunday: Third Provider + End-to-End + Polish

**Total: 12 hours focused work**

#### Hour 0-3: OneDrive Integration (3 hours)
- [ ] Register Azure app, get OAuth credentials
- [ ] `providers/onedrive.rs`
- [ ] Microsoft Graph API auth flow
- [ ] Upload to /Apps/keplr folder
- [ ] Download by ID
- [ ] Get storage quota
- [ ] Test: upload/download cycle works
- [ ] Commit: "OneDrive working"

**Sunday Hour 3 Checkpoint:** All 3 providers can upload/download. If OneDrive is broken, ship with 2 providers and add OneDrive in v0.2.0.

#### Hour 3-6: Wire It All Together (3 hours)
- [ ] `cli/commands/init.rs` - Full setup wizard
- [ ] `cli/commands/shard.rs` - Encrypt → fragment → upload
- [ ] `cli/commands/recover.rs` - Download → reconstruct → decrypt
- [ ] `cli/commands/list.rs` - Query manifest
- [ ] `cli/commands/status.rs` - Check each provider
- [ ] Commit: "All 5 commands implemented"

#### Hour 6-9: End-to-End Testing (3 hours)
- [ ] Test 1: Small file (1MB) backup + recovery
- [ ] Test 2: Medium file (50MB) backup + recovery
- [ ] Test 3: Large file (500MB) backup + recovery
- [ ] Test 4: Resilience - delete 1 fragment, recover from 2
- [ ] Test 5: Wrong passphrase - graceful failure
- [ ] Test 6: Provider offline simulation
- [ ] Fix bugs found
- [ ] Commit: "Bug fixes from E2E testing"

**Sunday Hour 9 Checkpoint:** All 6 acceptance criteria pass. If not, fix critical bugs only. Skip non-critical for v0.2.0.

#### Hour 9-11: Polish (2 hours)
- [ ] Better error messages (no Rust panics in user output)
- [ ] Progress bars during upload/download (indicatif crate)
- [ ] Colored output for status command
- [ ] README.md with installation + usage
- [ ] Commit: "Polish + README"

#### Hour 11-12: Ship (1 hour)
- [ ] Tag `v0.1.0` in git
- [ ] Push to private GitHub repo
- [ ] Write a personal note: "v0.1.0 shipped, here's what works, here's what's next"
- [ ] Sleep

**You're done. Take Monday off.**

---

## 4. Stop Conditions (Decision Tree)

**Use this if you fall behind. Don't try to power through.**

### Saturday Night (after Hour 12)

**State A: Both providers (Google + Dropbox) working end-to-end**
→ Continue as planned Sunday

**State B: Only Google Drive working**
→ Sunday morning: try Dropbox once more (2 hours max)
→ If still broken at noon Sunday: ship with 1 cloud provider + local folder fallback
→ Add Dropbox + OneDrive in v0.2.0

**State C: No providers working, only crypto + CLI shell**
→ Sunday: focus on getting ONE provider to work
→ Drop scope to: 1 provider + 4 commands (skip status)
→ Ship that. Real artifact > broken ambitious version.

### Sunday Hour 9 (3 hours before ship)

**State A: All 6 acceptance criteria pass**
→ Polish phase, ship on time

**State B: 4-5 criteria pass, 1-2 bugs**
→ Fix only critical bugs
→ Document remaining as known issues
→ Ship anyway

**State C: <4 criteria pass**
→ Ship what works, label as v0.1.0-alpha
→ Continue next weekend
→ Do NOT skip sleep to fix it

---

## 5. Mandatory Checkpoints

**Set actual phone alarms for these times:**

```
Saturday 12pm: Crypto checkpoint
  → All unit tests pass? Yes/No
  → If No: simplify scope NOW

Saturday 6pm: First provider checkpoint
  → Can upload/download via Google Drive? Yes/No
  → If No: stay on Google Drive, drop others

Saturday 11pm: Hard stop
  → Save state, commit, sleep
  → Even if "almost done"

Sunday 12pm: Multi-provider checkpoint
  → Can upload to 2+ providers? Yes/No
  → If No: ship single-provider version

Sunday 6pm: Code freeze
  → No new features
  → Bugs only
  → Even if features feel close

Sunday 9pm: Ship checkpoint
  → Tagged v0.1.0? Yes/No
  → If No: ship as v0.1.0-alpha and call it done
```

---

## 6. What Counts as "Done"

You are NOT shipping a polished product. You are shipping **proof of concept**.

**"Done" means:**
- ✅ It works for YOU on YOUR machine
- ✅ You can demo it to someone in 2 minutes
- ✅ The code is committed to git
- ✅ A README explains what it does
- ✅ The acceptance criteria pass

**"Done" does NOT mean:**
- ❌ Perfect code quality
- ❌ Comprehensive tests (just P0 tests)
- ❌ Beautiful CLI output
- ❌ Documentation for every function
- ❌ Bulletproof error handling
- ❌ Cross-platform tested
- ❌ Anyone else has used it

---

## 7. Pre-Weekend Setup (Do BEFORE Saturday)

**This is critical. Do this Friday night, not Saturday morning.**

### OAuth Setup (1-2 hours, do Friday)

These are async tasks that have nothing to do with code. Get them out of the way.

**Google Drive:**
1. Go to console.cloud.google.com
2. Create new project: "keplr-mvp"
3. Enable Google Drive API
4. Create OAuth2 credentials (Desktop app)
5. Download `credentials.json`
6. Save to `~/.config/keplr/secrets/google.json`

**Dropbox:**
1. Go to dropbox.com/developers/apps
2. Create new app
3. Choose "App folder" access type
4. Name: "keplr"
5. Note App key + App secret
6. Save to `~/.config/keplr/secrets/dropbox.json`

**OneDrive:**
1. Go to portal.azure.com → App registrations
2. New registration: "keplr"
3. Add Microsoft Graph API permissions: Files.ReadWrite.AppFolder
4. Note Application ID + Secret
5. Save to `~/.config/keplr/secrets/onedrive.json`

### Local Setup (30 min, do Friday)

```bash
# Install Rust if needed
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Verify
rustc --version  # Should be 1.75+

# Install useful tools
cargo install cargo-watch
cargo install cargo-edit

# Create project directory
mkdir -p ~/projects
cd ~/projects

# Set up secrets directory
mkdir -p ~/.config/keplr/secrets

# Set up Codex/Claude Code in this directory
# (depends on which tool you're using)
```

---

## 8. Risk Register

| Risk | Probability | Impact | Mitigation |
|------|-------------|--------|------------|
| OAuth eats Saturday | High | High | Friday OAuth setup |
| MEGA-style auth issues | N/A | N/A | Picked OneDrive instead |
| Crypto bugs | Medium | High | Use battle-tested crates |
| Streaming complexity | N/A | N/A | 1GB in-memory cap |
| Burnout Saturday night | High | High | Mandatory 11pm stop |
| Codex generates broken code | Medium | Medium | Verify each module before next |
| Scope creep | Very High | High | This PRD; refer often |
| OneDrive Azure config | Medium | Medium | Friday setup |

---

## 9. Success Definition

**Minimum success:** v0.1.0-alpha shipped with:
- 1+ provider working
- 3+ commands working
- Code committed to git
- README written

**Target success:** v0.1.0 shipped with:
- 3 providers working
- 5 commands working
- All acceptance criteria pass
- Polish minimal but acceptable

**Stretch success:** v0.1.0 + extras:
- All of target
- Plus: progress bars
- Plus: clean error messages
- Plus: 1 friend can install it

**You ship at minimum success or better. Period.**

---

## 10. Post-Weekend

**Do not start v0.2.0 immediately.** Take a few days.

**Then ask yourself:**
1. Did I actually use it?
2. What broke?
3. What annoyed me?
4. Would I show it to a friend?

**Those answers drive v0.2.0 priorities. Not Claude. Not Grok. Your real usage.**

---

**Now read PROJECT_SCAFFOLD.md and FEATURE_LIST.md.**
