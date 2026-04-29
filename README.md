# keplr

Encrypted distributed backup using Shamir's Secret Sharing.

## What is keplr?

`keplr` is a CLI tool that backs up a file by compressing it, encrypting it, splitting the encrypted blob into shards, and storing those shards across multiple cloud providers. The design goal is simple resilience: no single provider holds the full backup, but any 4 of the 8 shards can reconstruct it. Metadata stays local in a SQLite manifest so the tool can track files and fragment locations. This is a scope-locked MVP intended for personal use.

## Status

Pre-alpha v1 spec - personal use only, breaking changes expected.

## Installation

Requirements:

- Rust 1.75+
- Linux or macOS

From source:

```bash
cargo install --path .
```

Initialize bundled third-party sources when you need Mega support:

```bash
git submodule update --init --recursive
scripts/build_megacmd.sh
```

If you select `mega` during `keplr init` and no usable `mega-*` binaries are present, keplr will attempt to run `scripts/build_megacmd.sh` automatically before authenticating Mega.

## Quick Start

```bash
keplr init
keplr shard ~/important.pdf ~/videos/*.mp4 --delete-after-upload
keplr list
keplr recover <file-id>
```

`keplr init` now shows the provider catalog as a selectable checklist. Existing connections start checked, deselecting removes saved credentials for that provider, and newly selected providers open their login flow only when needed.

## How It Works

- Files are compressed with zstd.
- Files larger than 1GB are split into sequential chunks of up to 1GB.
- The compressed bytes of each chunk are encrypted with AES-256-GCM.
- The encryption key is derived from your passphrase with Argon2id.
- Each encrypted chunk is split with Shamir's Secret Sharing using a 4-of-8 layout.
- Every backup is distributed across all 8 supported providers.
- The supported provider catalog is Google Drive, Dropbox, OneDrive, MEGA, Box, MediaFire, Yandex.Disk, and Koofr.
- A local SQLite manifest tracks file, chunk, and fragment metadata.

## Limitations

- 10GB maximum logical file size
- 1GB maximum per chunk
- 8 providers required for the full backup layout
- CLI only, no GUI
- Linux and macOS only

## Configuration

- Config: `~/.config/keplr/config.toml`
- Manifest: `~/.config/keplr/manifest.db`
- Secrets: `~/.config/keplr/secrets/`

## Mega Packaging

- `MEGAcmd` is vendored as the `third_party/MEGAcmd` git submodule.
- `scripts/build_megacmd.sh` builds and installs the upstream binaries under `vendor/megacmd/<platform>/`.
- Selecting `mega` during `keplr init` triggers that build automatically when no bundled or system `mega-*` commands are available.
- The Mega provider looks for bundled `mega-*` binaries in `vendor/megacmd/<platform>/bin`, then `vendor/megacmd/bin`, then `libexec/megacmd/bin`, and finally falls back to `PATH`.
- Override discovery with `KEPLR_MEGACMD_BIN_DIR` if you need a custom install location.

## Roadmap

See [architecture/FEATURE_LIST.md](architecture/FEATURE_LIST.md).

- later: standalone `delete`, `export-manifest`, streaming
- v0.3.0: GUI, mobile app, scheduling

## License

MIT
