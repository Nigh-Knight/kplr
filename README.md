# keplr

Encrypted distributed backup using Shamir's Secret Sharing.

## What is keplr?

`keplr` is a CLI tool that backs up a file by compressing it, encrypting it, splitting the encrypted blob into shards, and storing those shards across multiple cloud providers. The design goal is simple resilience: no single provider holds the full backup, but any 2 of the 3 shards can reconstruct it. Metadata stays local in a SQLite manifest so the tool can track files and fragment locations. This is a scope-locked MVP intended for personal use.

## Status

Pre-alpha v0.1.0 - personal use only, breaking changes expected.

## Installation

Requirements:

- Rust 1.75+
- Linux or macOS

From source:

```bash
cargo install --path .
```

## Quick Start

```bash
keplr init
keplr shard ~/important.pdf
keplr list
keplr recover <file-id>
```

## How It Works

- Files are compressed with zstd.
- The compressed bytes are encrypted with AES-256-GCM.
- The encryption key is derived from your passphrase with Argon2id.
- The encrypted blob is split with Shamir's Secret Sharing using a 2-of-3 layout.
- One fragment is uploaded to each provider: Google Drive, Dropbox, and OneDrive.
- A local SQLite manifest tracks file metadata and fragment locations.

## Limitations

- 1GB maximum file size
- 3 providers only
- CLI only, no GUI
- Linux and macOS only

## Configuration

- Config: `~/.config/keplr/config.toml`
- Manifest: `~/.config/keplr/manifest.db`
- Secrets: `~/.config/keplr/secrets/`

## Roadmap

See [architecture/FEATURE_LIST.md](architecture/FEATURE_LIST.md).

- v0.2.0: `delete`, `export-manifest`, MEGA support, streaming
- v0.3.0: GUI, mobile app, scheduling

## License

MIT
