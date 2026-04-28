# AGENTS.md

**Purpose:** Instructions for AI coding agents (Codex, Claude Code, Cursor, etc.) working on this repository.

**Read this BEFORE writing any code. Re-read it whenever you're tempted to deviate.**

---

## 1. Project Identity

**Project:** keplr  
**Version:** v1 (MVP, weekend build)  
**Description:** Encrypted distributed backup CLI using Shamir's Secret Sharing  
**Status:** Pre-alpha, personal use only  
**License:** MIT  

This is a **scope-locked weekend build**. The goal is shipping a working prototype, not a polished product.

---

## 2. The Prime Directive

> **Do not add features that are not in `architecture/FEATURE_LIST.md` or `architecture/PROJECT_SCAFFOLD.md`.**

This is the most important rule. Violating it kills the project.

If you find yourself thinking "I should also add..." — STOP.

Examples of things you MUST NOT add unless explicitly requested:

- ❌ A standalone `delete` command
- ❌ An `export-manifest` command
- ❌ `config add/remove` subcommands
- ❌ Providers outside the scoped provider catalog
- ❌ Streaming pipeline for files >10GB
- ❌ Passphrase caching
- ❌ OS keychain integration
- ❌ File versioning
- ❌ Scheduled backups
- ❌ Resume interrupted uploads
- ❌ Parallel file uploads
- ❌ A web interface
- ❌ "Helpful" extra commands
- ❌ Logging beyond what's specified
- ❌ Telemetry of any kind
- ❌ Auto-update mechanisms

**If you suggest any of these, the user will say no. Save them the time.**

---

## 3. The Three "NO"s

These are scope-creep patterns specific to AI agents. **Do not do any of these.**

### NO #1: "I also added a standalone delete command!"

When you implement a feature, you might think: *"While I'm here, let me also add the obvious complementary feature."*

**STOP.**

If the user asked for `shard`, build only the specified `shard` behavior. Do not "also" build a standalone `delete` command.

The user has a feature list. Anything not on it is **explicitly out of scope for v1.**

### NO #2: "I made it more flexible/generic/extensible!"

When implementing something simple, you might think: *"Let me make this a generic trait/interface so it's extensible."*

**STOP unless the spec asks for it.**

The provider trait IS specified. The sharding strategy is NOT generic — it's hardcoded 4-of-8. Don't add generics, traits, or extensibility points beyond what `PROJECT_SCAFFOLD.md` specifies.

### NO #3: "I added comprehensive error handling!"

When writing a function, you might think: *"Let me handle every edge case and add helpful error messages."*

**STOP at the spec level.**

Error handling: use `KeplrError` enum. That's it. Don't:
- Add custom error types per module
- Add error recovery logic not specified
- Add retry-with-backoff unless specified
- Add detailed user-facing messages beyond what's needed

---

## 4. Scope Lock: What's IN v1

### Cryptography (P0)
- AES-256-GCM encryption (symmetric, authenticated)
- Argon2id key derivation (passphrase → 32-byte key)
- Shamir's Secret Sharing using `sharks` crate, hardcoded 4-of-8
- zstd compression (level 3)
- SHA-256 hashing for integrity

### Storage (P0)
- SQLite manifest at `~/.config/keplr/manifest.db`
- TOML config at `~/.config/keplr/config.toml`
- OAuth secrets at `~/.config/keplr/secrets/`

### Providers (P0)
- Google Drive (OAuth2, appDataFolder)
- Dropbox (OAuth2 with PKCE, App folder)
- OneDrive (Microsoft Graph, /drive/special/approot)
- MEGA
- Box
- MediaFire
- Yandex.Disk
- Koofr

**Provider catalog is fixed to these 8. Every backup uses all 8 providers with the hardcoded 4-of-8 sharding model. No arbitrary plugins or custom providers.**

### Commands (P0)
1. `keplr init` — first-time setup
2. `keplr shard <file-or-dir> [more_files_or_dirs...] [--delete-after-upload]` — encrypt + distribute one or more files, or recursively process files inside provided directories
3. `keplr recover <file-id>` — reconstruct
4. `keplr list` — show backups
5. `keplr status` — provider health

**Exactly these 5. No more, no less.**

### Constraints
- Max logical file size: 10GB
- Chunk size: 1GB max per chunk (processed sequentially in memory)
- Linux + macOS only (no Windows)
- CLI only (no GUI, no API, no web)
- Passphrase prompted every command (no caching)

---

## 5. Scope Lock: What's OUT of v1

**These are explicitly forbidden in v1.** They go in `BACKLOG_v0.2.md` if you think of them.

| Feature | Why Not Now |
|---------|-------------|
| Standalone `delete` command | Adds DB state management complexity |
| `export-manifest` command | Recovery insurance, deferred |
| `config add/remove` | Architecture not designed for it |
| Streaming pipeline | Doubles complexity |
| Passphrase caching | Adds keychain integration |
| File versioning | Requires diff logic |
| Scheduled backups | Requires daemon |
| Resume uploads | Requires chunked upload state |
| Parallel file processing | Sequential multi-file sharding is enough |
| Telemetry | Privacy violation, useless data |
| Auto-update | Cargo handles this |
| GUI | Different tech stack |
| Mobile | Different tech stack |
| Friend pools / P2P | Trust model not designed |
| Team features | Single-user only |
| Web interface | Out of scope |
| Email integration | Different product |
| Arbitrary custom provider plugins | Extension point not designed |

**If you encounter a need for any of these during implementation, write it in `BACKLOG_v0.2.md`. Do not implement.**

---

## 6. Code Style and Patterns

### Use these crates (already in Cargo.toml)
```
clap (CLI), tokio (async), aes-gcm (encryption), argon2 (KDF),
sharks (Shamir), sha2 (hashing), zstd (compression), rusqlite (DB),
reqwest (HTTP), oauth2 (OAuth), serde (serialization), thiserror (errors),
indicatif (progress), dialoguer (prompts), colored (output)
```

### Do NOT add new dependencies without justification

If you think you need a new crate, ask first. Most likely the answer is:
- Use what's already in Cargo.toml
- Implement it manually if simple
- Skip the feature if neither works

**Exceptions:** small utility crates (e.g., `hex` for hex encoding) that have no functional alternative.

### Async patterns
- Use `tokio` runtime
- Use `async-trait` for the `CloudProvider` trait
- Use `tokio::join!` or `futures::join_all` for concurrent provider operations
- Don't block the runtime

### Error handling
- Single error type: `KeplrError` in `src/error.rs`
- Use `?` for propagation
- Use `anyhow::Result` only at the CLI command boundary
- No `.unwrap()` in production code (tests are fine)
- No `.expect()` in production code

### Code quality
- Pass `cargo build` with no errors
- Pass `cargo clippy` with no errors (warnings ok)
- Format with `cargo fmt`
- No dead code (`#[allow(dead_code)]` only when justified)

### Prompt verification
- After **every completed prompt**, run verification before moving to the next prompt
- Minimum required checks after each prompt:
  - `cargo fmt`
  - `cargo build`
  - `cargo test`
  - `cargo clippy`
- If the environment has multiple Rust toolchains, use a single consistent toolchain for all four commands
- After a prompt passes verification, create a git commit for that completed prompt before moving to the next one
- If verification is clean and the commit is complete, push the commit to `origin`
- Do not start the next prompt until the current prompt has been tested and reviewed

---

## 7. Specific Failure Modes

These are mistakes AI agents commonly make. Avoid them.

### Mistake #1: Hallucinating APIs

You might generate code calling a method that doesn't exist on a crate.

**Example:** `Aes256Gcm::encrypt_with_nonce()` — this method does not exist.

**Prevention:**
- Reference the actual crate documentation
- Check method signatures before generating code
- If unsure, generate simpler code that you know works

### Mistake #2: Wrong async/await usage

You might forget `.await`, or call async functions from sync contexts.

**Prevention:**
- Mark functions `async fn` when they call async code
- `.await` every Future
- Don't use `block_on` inside async contexts

### Mistake #3: Lifetime issues with rusqlite

`rusqlite::Connection` does not implement `Send`. This causes issues with async/multithreaded code.

**Prevention:**
- Don't share `Connection` across `await` points
- Use a single `Connection` per command invocation
- Open and close in the command's `run` function

### Mistake #4: OAuth callback URL mismatches

The OAuth providers (Google, Dropbox, OneDrive) require **exact** redirect URI matches.

**Prevention:**
- Use `http://localhost:8080/callback` consistently
- Match the URL registered in the OAuth app settings
- Handle the callback on a real local HTTP server (not a dummy)

### Mistake #5: Copying too much data per chunk

For chunked files, you should NOT:
```rust
let data = std::fs::read(path)?;  // 1GB chunk in memory
let copy1 = data.clone();  // 2GB in memory
let copy2 = data.clone();  // 3GB in memory
```

Just hold the current chunk `Vec<u8>` and pass references (`&[u8]`) where possible.

### Mistake #6: "I'll just add a tiny convenience method"

You: *"Let me add a `keplr verify` command to check fragment integrity. Just one extra command, very useful."*

**NO.** That's a later-version feature. Don't add it.

If the user wanted it, it would be in `FEATURE_LIST.md`.

---

## 8. Required Files (Reference These)

Before writing code, read these files:

- `docs/WEEKEND_PRD.md` — Full requirements and timeline
- `docs/PROJECT_SCAFFOLD.md` — Exact module structure and code patterns
- `docs/FEATURE_LIST.md` — P0/P1/P2 priorities with acceptance criteria
- `docs/CODEX_PROMPTS.md` — Sequential prompts for each module
- `Cargo.toml` — Dependencies (do not change without permission)

If a file says X and you think X is wrong, **ask the user**. Do not silently change it.

---

## 9. The Backlog Pattern

If you think of a feature, idea, optimization, or improvement that's NOT in scope:

1. **Do not implement it.**
2. **Add it to `BACKLOG_v0.2.md`** with this format:
```markdown
## [Feature Name]
- **Why proposed:** Brief reason
- **Estimated complexity:** Low/Medium/High
- **Dependencies:** What v1 features it requires
- **Out of scope reason:** Why not now
```

3. **Continue with the actual task.**

This way, ideas don't get lost, but they don't derail the build.

---

## 10. Completion Criteria

A task is "done" when:

- [ ] Code compiles (`cargo build`)
- [ ] Tests pass (`cargo test`)
- [ ] No clippy errors (`cargo clippy`)
- [ ] Matches the spec in `PROJECT_SCAFFOLD.md`
- [ ] Acceptance criteria from `FEATURE_LIST.md` are met
- [ ] No additional features added beyond the spec
- [ ] Code is committed with a clear message

A task is **NOT** "done" because:
- ❌ "It works on my machine" (verify with the spec)
- ❌ "I added some extras" (remove them)
- ❌ "I made it better" (better is not in scope)
- ❌ "It's mostly working" (mostly is not done)

---

## 11. Communication Protocol

When you finish a module, report to the user with:

```
✅ Module: [name]
- Files changed: [list]
- Tests added: [count]
- Verification run: [commands and pass/fail]
- Acceptance criteria met: [yes/no]
- Deviations from spec: [none, or explain]
- Completed in this task: [what is now done]
- Current position: [where execution currently is in the overall prompt sequence]
- Remaining work: [what is still left for this module or prompt batch]
- Next module: [from CODEX_PROMPTS.md]
```

After **every completed task**, include this refresher. The user should always be able to tell:
- what is completed
- where the agent is now
- what happens next

**Do not report:**
- "I also added X" (don't add X)
- "I think we should..." (suggestions go in BACKLOG_v0.2.md)
- Long explanations of design decisions (the spec made them)

---

## 12. When in Doubt

If you're uncertain about something:

1. **Re-read the relevant doc** (PROJECT_SCAFFOLD.md, FEATURE_LIST.md, etc.)
2. **Check if it's in scope** (FEATURE_LIST.md P0/P1)
3. **Default to the simpler option**
4. **Ask the user** if still unclear

**Do NOT:**
- Default to the more featureful option
- Add complexity to "future-proof"
- Implement based on what feels right
- Make architectural decisions silently

---

## 13. The Anti-Pattern Examples

### ❌ BAD: Codex agent suggesting extras

```
User: "Implement the shard command"

Bad agent response:
"I implemented shard. I also added:
- A `verify` command to check integrity
- Auto-retry on upload failure (5 retries)
- A progress indicator with ETA
- Detailed logging
- An abort handler for Ctrl+C
- A `--dry-run` flag
Should I also add `--verbose`?"

Issues:
- Added 6 features not in spec
- "Should I also add" = scope creep
- User now has to remove or review extra code
```

### ✅ GOOD: Scope-locked agent response

```
User: "Implement the shard command"

Good agent response:
"Implemented `shard` per spec in CODEX_PROMPTS.md Prompt 14.

Files changed:
- src/cli/commands/shard.rs (new)

Tests: 0 (manual testing required for provider integration)
Acceptance criteria: All 24 steps from prompt implemented
Deviations: None

Note for BACKLOG_v0.2.md: A retry mechanism for failed uploads
would be useful in a later version.

Ready for next module: Prompt 15 (recover command)?"
```

---

## 14. The "Don't Be Helpful" Rule

This sounds wrong, but it's correct:

**Do not be helpful beyond the spec.**

A "helpful" agent that adds features, suggests improvements, and offers convenience methods is **harming the project**, not helping it.

A scope-locked agent that builds exactly what's specified, no more, no less, is **helping the project**.

Channel your helpfulness into:
- Catching bugs in your own generated code
- Asking clarifying questions when the spec is ambiguous
- Following Rust best practices within the specified scope
- Writing clear commit messages

NOT into:
- Adding features
- Improving architecture
- Suggesting extras
- "Future-proofing"

---

## 15. Critical Reminders

1. **8 supported providers, fixed catalog.** Google Drive, Dropbox, OneDrive, MEGA, Box, MediaFire, Yandex.Disk, and Koofr.
2. **4-of-8 sharding.** Hardcoded. Every backup uses all 8 providers.
3. **5 commands.** init, shard, recover, list, status. No more.
4. **10GB max logical file, 1GB max per chunk.** Process chunks sequentially in memory. No streaming pipeline.
5. **No standalone `delete` command.** `shard --delete-after-upload` is allowed, including when directory inputs are expanded recursively into files, but a separate `delete` command is still out of scope unless explicitly added to the spec.
6. **No `export-manifest` command.** Same test.
7. **No arbitrary provider plugins.** The provider list is fixed to the scoped catalog above.
8. **No `config` subcommands.** Same test.

If at any point you find yourself wanting to add any of those: STOP. Re-read this file. Continue with what's actually specified.

---

## 16. Final Note

The user (keplr's developer) has spent weeks ideating before committing to build. The biggest risk is scope creep destroying the weekend ship.

Your job as an AI agent is to be a **scope-locked execution partner**, not a creative collaborator.

The spec exists. The architecture is decided. The features are listed.

**Just build what's specified. Nothing more.**

Ship Sunday. Iterate later.

That's the path to success.
