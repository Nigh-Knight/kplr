# kplr — clean rebuild

**Status: requirements and handoff only. No replacement application exists yet.**

kplr is an open-source, Rust-based, modular external-storage manager. It unifies storage accounts behind one library, helps users move files off their devices, and manages protection, placement, integrity, provider health, and file lifecycle.

The immediate motivation is freeing space on an Android/Samsung phone without losing files. Videos and images dominate, followed by audio, archives, installers, documents, and finally apps. This is not an Android app-data backup or internal-storage expansion product.

## Read these in order

1. [Project direction and requirements](docs/PROJECT.md)
2. [Safety, architecture boundaries, and verification](docs/ENGINEERING.md)
3. [Provider evidence and unresolved checks](docs/PROVIDERS.md)
4. [Session handoff and legacy recovery inventory](docs/HANDOFF.md)
5. [Conversation coverage audit, smaller issues, and decision provenance](docs/COVERAGE-AUDIT.md)

## Product shape

- **Core:** reusable Rust capabilities shared by interfaces and future integrations.
- **PWA:** mobile storage-management interface, deployed to Cloudflare Pages using its supplied `pages.dev` address. No purchased domain, custom recipient-sharing viewer, or self-hosted file server is required by the chosen direction.
- **CLI/TUI:** one `kplr` entry point for both navigating the remote library and managing the entire system: providers, module instances, health, logs, jobs, rotations, and recoverability.
- **Future integrations:** desktop and file-manager modules (the user called one `kplr-thunbar`), using Core rather than reimplementing storage rules.
- **Providers:** external backends, not interfaces users should need to visit routinely.
- **Sharing:** explicitly exported temporary copies uploaded to a third-party sharing API; recipients use that service's existing page.

Durable catalogs, file objects, policies, and operation records are intended to live on external sources. Clients access them on demand; the laptop must not be the sole storage or recovery dependency.

## Repository arrangement

The previous checkout is preserved at `/home/kepler/Projects/kplr-archive`, including its uncommitted changes. Do not clean, reset, delete, or modify that archive casually.

This directory is a separate Git clone with the same origin:
`https://github.com/Nigh-Knight/kplr.git` (GitHub redirected the legacy `keplr.git` URL during the initial push).

The rebuild uses an **orphan branch named `rebuild`**: a clean tracked tree with a new root commit. Legacy history remains available through `main` and the archived checkout. Because the histories are unrelated, eventual promotion to `main` needs a deliberate Git decision; do not force-push or casually merge unrelated histories. See the handoff.

## Working agreement

The user explicitly does **not** want RPIV workflows/stages used on this project. Work directly. Commit completed, verified increments. New requirements override stale legacy documents; legacy recovery compatibility remains a hard safety constraint.

There is no Cargo project yet, so no Rust build/test results are claimed. Do not mistake this README for documentation of an already implemented system.
