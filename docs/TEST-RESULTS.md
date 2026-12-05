# Verification record

All commands below ran in `/home/kepler/Projects/kplr` on branch `rebuild`, against synthetic or disposable local state. The archive, installed CLI, personal catalog, secrets, live provider accounts, and Cloudflare deployment were not used.

## Rust workspace

- `cargo test --workspace --locked`: passed. Core storage suite: 11 tests; transport: 17 tests; CLI unit/component and binary tests: 18 unit/component + 2 real-binary integration tests; remaining workspace/doc tests also passed.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: passed.
- `cargo fmt --all -- --check` and `git diff --check`: passed.
- `cargo build --locked -p kplr-cli`: passed.
- `nix build --no-link`: passed for the pinned native package.

Core tests include authenticated envelope round trips, wrong keys/context, tamper/truncation, nonce variation, empty/plain/encrypted/single/resilient objects, multichunk exact recovery, missing/corrupt pieces, catalog CAS conflicts, rotation at every persisted state, transient retry backoff, partial retirement retry, concurrent publication conflict, corrupt destination, explicit catalog copy/restore, unauthorized failure, redacted diagnostics, and bounded event retention.

Transport tests include real localhost HTTP round trips, conditional headers, official SigV4 vectors, redirect rejection, bounded responses, timeout classification, missing/weak ETags, endpoint validation, and redacted errors. This is not authenticated cloud-provider conformance.

Legacy recovery is an independent crate with its own lockfile. `cargo test --locked --manifest-path crates/kplr-legacy/Cargo.toml` passed: 1 library, 2 CLI, and 15 integration tests. Fixtures cover documented legacy Shamir/RS variants, wrong passphrases, missing/corrupt fragments, malformed metadata, bounded decompression, immutable inputs, and create-new outputs. This does not prove recovery of the personal catalog.

## Native TUI and CLI

`python3 crates/kplr-cli/tests/terminal_smoke.py target/debug/kplr` passed for standard fallback and simulated Kitty enhanced-key detection. It exercised navigation, resize, alternate-screen restoration, and terminal-attribute cleanup. CLI integration exercised upload → verify → exact recovery → rotation → catalog backup → restart.

The TUI has a TestBackend suite and an actual PTY smoke test. No real Kitty GUI screenshot, Windows permission test, or power-loss/fsync fault-injection run was performed.

## WASM/PWA

- `nix develop --command bash scripts/build-web.sh`: passed release WASM link and strict bundle allowlist/credential-pattern check (11 assets; generated `dist/` is ignored).
- `node web/safety.test.mjs`: passed configuration boundaries, secret-safe errors, download names, stale health labels, and shell-only service-worker assertions.
- `nix develop --command npx playwright test`: passed one browser scenario using pinned Chromium against the actual Rust loopback service and static bundle. It covered: recovery-kit connection, upload, PWA listing, CLI listing/recovery against the same catalog, exact browser download, verify, rename, rotation, catalog backup, redacted diagnostics, degraded recovery after a missing piece, responsive widths 320/390/768/1440, axe WCAG checks, offline/reconnect, no local/session storage, and no provider-object caching.
- Final rendered browser captures were inspected at mobile and desktop sizes. The PWA uses black/OLED ground, mint actions, violet navigation, amber uncertainty, generic file icons, keyboard focus treatment, reduced-motion behavior, and no file previews.

No Pages deployment or browser-origin test against a real provider was performed. Browser CORS, credential scopes, refresh/revocation, provider quotas, and device memory remain unverified.
