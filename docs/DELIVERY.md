# Rebuild delivery checklist

Status is evidence, not aspiration. This branch is a locally tested first release, not a live-provider or deployed-service certification.

## Delivery gates

- [x] Read all six handoff documents; verify `rebuild`; preserve archive and personal state.
- [x] Reproducible Rust workspace, pinned Nix/dev tools, isolated namespaces.
- [x] Shared Core: encrypted catalog, authenticated chunks, integrity, 2+1 Reed–Solomon and single-copy policy, exact-byte recovery (32 MiB file cap).
- [x] Object-store boundary: conditional catalog updates, loopback test service, bounded native/browser HTTP and S3/SigV4 paths with meaningful redacted errors.
- [x] Core durable rotation scheduler/executor: copy, readback verify, publish, independent catalog backup before retirement, crash/retry/conflict handling; native/browser foreground execution surfaces.
- [x] Core health, bounded redacted events, diagnostic export, independent catalog recovery copy.
- [x] Native CLI and integrated TUI: library/providers/jobs/health/logs, filtering, keyboard navigation, recovery, narrow-layout fallback, Kitty feature detection.
- [x] Static mobile PWA using real Rust Core/WASM: connection, upload, browse, recovery, policy controls, health/jobs, offline/reconnect, secret-safe shell caching.
- [x] Temporary export boundary preserves canonical content and requires explicit consent; live sharing service qualification remains separate.
- [x] Legacy synthetic compatibility checks and explicit non-destructive recovery instructions.
- [x] Formatting, locked builds, clippy, Core/transport/CLI/legacy/browser/TUI tests, actual launch and responsive review.
- [ ] Independent paid safety review. Two review attempts stopped before findings because the configured model route returned insufficient credit; no signoff is claimed.
- [x] User-approved Cloudflare Pages deployment at https://kplr.pages.dev; Google OAuth External/In production configured with real public URLs and origin. No billing attached or paid add-ons.
- [ ] Actual Google app consent and disposable Drive/appData readback/CAS/CORS qualification; still not claimed from synthetic tests.

## Verified locally

- `cargo test --workspace --locked`: 64 tests passed: Core 1 crypto + 13 integration, transport 30 (including 13 Drive local HTTP tests), CLI 18 unit/component + 2 binary tests.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: passed.
- `cargo fmt --all -- --check` and `git diff --check`: passed.
- `python3 crates/kplr-cli/tests/terminal_smoke.py target/debug/kplr`: standard fallback and simulated Kitty detection passed, including navigation, resize, alternate-screen restoration, and terminal cleanup.
- `cargo test --locked --manifest-path crates/kplr-legacy/Cargo.toml`: 1 library, 2 CLI, 15 integration tests passed.
- `nix develop --command bash scripts/build-web.sh`: release WASM link and 98-asset bundle allowlist/credential-pattern check passed.
- `node web/safety.test.mjs`, `node web/drive-session.test.mjs`, and 3 public-asset integrity tests: passed.
- `KPLR_TEST_PORT=14174 nix develop --command npx playwright test`: 6 scenarios passed, including normal appData discovery across fresh browsers and automatic missing-catalog repair. Existing real Rust loopback flow retains PWA ↔ CLI recovery/rotation, responsive/axe/offline checks. Four Drive scenarios use real WASM with intercepted synthetic Google responses: prepared-kit/reload completion, exact recovery, kit/token exclusion, expiry, cancellation, rejected-token reauthorization, and fail-closed stale-write checks. No live Google requests were made.
- `nix build --no-link`: passed for the native package.

Application tests used disposable local directories or synthetic fixtures. No personal catalog/listing or old provider secret was read, and no live Drive upload/appData mutation performed. Separately, user-approved Google project/OAuth configuration and Cloudflare Pages deployment were performed; no billing or paid add-ons.

## Approval-dependent, not silently complete

- Live provider accounts, credentials, test uploads, deletion/rotation tests, actual Pages-origin CORS, and authenticated S3/R2 conformance.
- Cloudflare project selection/deployment/account settings/billing.
- Always-on rotation execution. The native `run`/`run --watch` and PWA foreground pass work only while a client executor is active.
- Legacy personal-data inspection/recovery/migration and any retirement of old copies.
- External temporary-sharing API upload, expiration, deletion, and recipient preview verification. `storage.to` remains a candidate, not a cleared dependency; no Wormhole API is assumed.
- Real phone memory/performance and physical-device installation.

## Known product limits

- Whole-file Core/WASM API is capped at 32 MiB; large-file streaming/range workflows are not implemented.
- Development providers simulate four failure domains on one disk and are not archival redundancy.
- S3 catalog primary/recovery policy accepts dev or R2; other S3 endpoints blob-only. Separate normal Drive flow uses private appData bootstrap and automatic per-session disposable CAS qualification after connection consent. Same-account catalog checkpoints repair missing metadata, not account loss; independent recovery/mixed-provider/CLI Drive sessions remain unfinished. Actual Google consent/GIS/CORS/CAS is unverified. Public OAuth client is In production; Pages deployment and Branding URLs completed with approval. Actual Google account flow remains unverified.
- No automatic local source deletion; no recipient-facing viewer; no secret persistence in browser storage; no full-library offline mirror.
- No provider capacity discovery/OAuth refresh, registered module heartbeats, policy-driven recurring expiry rules, or orphan-object cleanup. Failed uploads/CAS conflicts may leave unreferenced objects, intentionally retained rather than risking deletion. Rotation jobs execute automatically when due under `run --watch`, but users currently schedule them explicitly.
- Native upload currently exposes confidentiality/redundancy flags; importance/replaceability/placement control is available in Core/PWA, not all CLI/TUI actions. TUI upload and provider-editing forms are not implemented; use CLI upload and explicitly selected configuration/reconnect.
- Catalog logs are bounded at 200 events; files and jobs are capped at 10,000 each and catalog size at 8 MiB. There is no job-history pruning UI yet. Primary catalog absence/recovery requires stopping other executors and verifying the restored snapshot; no rollback/fork detection against a malicious provider is claimed.
- The current declared Rust minimum is 1.88 to match the highest locked dependency requirements; the pinned Nix development toolchain is newer.
