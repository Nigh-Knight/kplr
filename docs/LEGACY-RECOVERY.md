# Offline legacy recovery (bounded compatibility tool)

The original installed application and archive remain untouched. This rebuild never reads their personal state by default. **Do not run this against the personal library without approving a read-only export/recovery exercise first.** No automatic migration, provider fetching, or deletion exists here.

## Implemented

A deliberately independent Rust crate and lockfile at `crates/kplr-legacy/` provides `kplr-legacy-recover`. It reads an explicitly supplied stable SQLite export and a local directory of downloaded fragment bytes. Each fragment file must be named exactly its lowercase UUID `fragments.id` (not provider_file_id). It reconstructs a selected file, authenticates, decompresses, validates exact length and full SHA-256, then creates a new output with mode 0600. It never overwrites output or modifies the manifest. Input symlinks, nonregular files, WAL/SHM/journal sidecars and unsafe IDs are rejected. Use stable, trusted local input directories; path ancestry is not a hostile multiuser sandbox.

Supported archive formats, source-inspected read-only:

- Argon2id v0x13, 65,536 KiB / 3 iterations / parallelism 4, 32-byte key; 16-byte standard-Base64 manifest salt.
- AES-256-GCM: nonce 12 bytes + ciphertext + tag 16 bytes, no AAD.
- Zstandard single frame per chunk, then concatenate chunks in index order; full-file SHA-256.
- `sharks = 0.5.0` whole-payload shares, including old manifests without `chunk_index` or `chunk_metadata`.
- `reed-solomon-erasure = 6.0.0` galois_8 raw padded shards, per-chunk threshold/total and encrypted length; no-parity k=n supported.

Source anchors in archive: `src/crypto/{key_derivation,encryption,fragmentation,compression}.rs`, `src/cli/commands/recover.rs`, `src/storage/manifest.rs`. Legacy `Manifest::open` performs schema initialization and is NOT used here.

## Usage after explicit approval and preparation of exports

```sh
nix develop
cargo build --locked --manifest-path crates/kplr-legacy/Cargo.toml
# Bash hidden prompt: no secret in command arguments or shell history.
read -r -s -p 'Legacy passphrase: ' legacy_passphrase; printf '\n'
printf '%s' "$legacy_passphrase" | crates/kplr-legacy/target/debug/kplr-legacy-recover \
  --manifest /approved/stable-export/manifest.db \
  --fragments /approved/stable-export/fragments \
  --file-id UUID-FROM-APPROVED-EXPORT \
  --output /new/nonexistent/recovered-file \
  --passphrase-stdin
unset legacy_passphrase
```

The stdin codec strips one trailing LF/CRLF; for a passphrase intentionally ending in newline, library callers must pass exact UTF-8 bytes. CLI supports up to 4096 passphrase bytes. No environment fallback or secret flag exists.

## Limits and evidence

Unix only. Current bounds: 128 MiB recovered file, 64 MiB manifest, 64 MiB fragment, 256 chunks, 8192 fragments, 256 MiB shard-work budget, 512 MiB cumulative fragment reads, Zstd window up to 128 MiB. These are conservative recovery-tool limits, NOT full legacy library compatibility. Large legacy files need a reviewed streaming extension. Do not split or rewrite an original manifest to bypass them.

`cargo test --locked --manifest-path crates/kplr-legacy/Cargo.toml` passes synthetic tests including all 2-of-3 Shamir and 5-of-7 RS subsets, mixed chunk metadata fallback, wrong passwords, corrupt/tampered data, missing fragments, malformed metadata, bounded decompression, immutable inputs, and create-new outputs. These fixtures establish codec behavior, not authenticated recovery of the user's existing 580 catalog records. No personal catalog or provider credentials were opened and no legacy remote objects were fetched.

The implementation agent stopped on provider billing error before final documentation/review; its saved code was inspected and tests rerun in the main session. A dedicated independent safety audit remains incomplete.
