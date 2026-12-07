# Verification record

## Normal-user Google appData flow and account setup (current)

- Approved Google project `kplr-nigh-knight` created, Drive API enabled, no billing. Console branding **kplr**, External audience, public web client registered for origin14173, five non-sensitive identity/Drive scopes saved. Public client ID configured; no secret committed. User explicitly accepted the required Google policy. Publish app is disabled until public Branding URLs are complete; still Testing, not public/live-qualified.
- Private unencrypted appData bootstrap discovery, pagination/metadata/schema/key validation, interrupted-create recovery, conflicting duplicates/missing-key protection and durable initialized marker tested. A fresh browser opens the same library/key without importing a kit. 30 transport tests (13 Drive tests) and 14 Core tests plus20 CLI tests =64 workspace tests pass after checkpoint addition; strict native lint passes.
- Same-account catalog checkpoints are separate from independent recovery evidence. Missing primary restores authenticated records with health reset; corrupt present catalog is preserved; both copies absent do not create an empty replacement. Rotation's independent-copy gate unchanged.
- Six browser scenarios pass using actual WASM and synthetic Google: revised normal cross-device flow, remembered reload, missing/corrupt catalog behavior, plus developer/local regressions. Normal navigation Library/Connections/Activity; Jobs/Recovery/dev/kit controls available only explicitly in developer mode. 98-asset release build passes, approximately2.56MB. Google APIs and GIS are intercepted in tests; no actual account consent or Drive uploads/readback/deletion performed.

## Earlier Google Drive functional increments

- `603f916`: Core native ID allocation/checkpoint test; retry/restart never reallocates a rotation destination.
- `e7b5f0b`: fixed-origin, bounded Drive transport; private marker/parent/role validation, exact metadata/media version checks, redacted errors, token-free durable config, conditional writes and explicit fresh-probe qualification.
- `333a7c7`: reserve IDs before content creation, idempotent same-folder setup, thin WASM session/qualification methods.
- `af372c9`, `506c711`: PWA Google authorization/create/open/prepared-kit completion, token-free kit export, cancellation/expiry/rejected-token reconnect. GIS script is user-loaded from Google, never bundled or cached.

Current checks: 59 workspace tests (Core13, transport26, CLI20); native and WASM-target strict clippy; release WASM build; JS safety/Drive-kit assertions; 3 public-asset integrity checks; 5 browser scenarios. Drive tests use local HTTP fixtures or intercepted Google-shaped responses with actual Rust/WASM, not authenticated Google. The real loopback dev-service browser scenario also passes. Browsers run on alternate test port14174 without disturbing an existing preview on14173. Bundle96 explicitly allowed files, approximately2.38MB.

No Google OAuth client was registered, no account authorized, no live upload/readback/delete, no actual Pages-origin CORS verification or deployment. In-app guide: `web/google-drive-setup.html`. Full approval/evidence boundary: `docs/GOOGLE-DRIVE.md`.

## Earlier rebuild baseline (historical counts)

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
