# kplr — clean rebuild

**Public PWA: https://kplr.pages.dev** · [Privacy](https://kplr.pages.dev/privacy.html) · [Deployment status](docs/DEPLOYMENT.md)

kplr is a modular external-storage manager: one Rust Core, a native CLI/TUI, and a static mobile-first PWA. It lets users browse and manage a remote catalog, upload with explicit confidentiality/redundancy/placement policies, verify exact-byte recovery, and run durable provider-rotation jobs.

This `rebuild` branch is a working first release for isolated development and selected provider integrations. It is **not** a migration of the existing personal library and it does not silently select the installed `~/.local/bin/kplr` or `~/.config/kplr` state.

## What is implemented

- `crates/kplr-core`: AES-256-GCM envelopes, SHA-256 integrity, 1 MiB chunks, resilient 2-data + 1-parity Reed–Solomon or single-copy policy, encrypted CAS catalog, recovery catalog copy, redacted diagnostics, and durable safe rotation with retry checkpoints.
- `crates/kplr-transport`: bounded native HTTP and browser Fetch object stores, conditional writes, redirect rejection, no-store browser requests, S3 path-style SigV4, and explicit configuration validation. Cloudflare R2 is the accepted S3 catalog target by configuration policy. The experimental Google Drive adapter adds native IDs, scoped metadata checks and a per-session disposable conditional-write qualification gate. No live account test has been run.
- `crates/kplr-cli`: one `kplr` binary with non-interactive commands, a five-view ratatui TUI, and an isolated loopback development object service.
- `crates/kplr-wasm` + `web/`: a real WASM Core bridge and tactile graphite/brushed-metal responsive PWA with connection/recovery-kit flows, policy-controlled upload, metadata-first library browsing, exact recovery, verification, jobs, diagnostics, catalog backup/restore, offline shell, and reconnect states.
- `crates/kplr-legacy`: a separate, read-only synthetic-fixture recovery tool for documented legacy SQLite exports and locally prepared fragments. It never migrates, deletes, or opens personal state automatically.
- `scripts/`: pinned-toolchain static build, strict bundle allowlist/secret-pattern check, loopback static preview server, and approval-gated Cloudflare Pages deployment script.

The first-release whole-file API is intentionally capped at **32 MiB** to bound browser/mobile memory. No automatic local source deletion exists. Resilient development providers are simulated domains on one disk, not independent archival copies.

## Safe local run

Use a fresh checkout and an explicit `.dev` namespace. Do not substitute your personal config or archive paths.

```sh
# Recommended pinned environment; does not install packages into your profile.
nix develop

# terminal 1
cargo run -p kplr-cli -- dev-server --data .dev/store --port 8787

# terminal 2
cargo run -p kplr-cli -- --config .dev/client.json init \
  --dev-url http://127.0.0.1:8787
cargo run -p kplr-cli -- --config .dev/client.json tui
```

The development service binds IPv4 loopback only, adopts only a new/marked store directory, serializes conditional object writes, and has no production authentication. Keep `.dev/` private and disposable. The config contains the vault key and is created exclusively with mode `0600`; save an independent private recovery copy before deleting or replacing it.

Useful commands:

```sh
cargo run -p kplr-cli -- --config .dev/client.json list
cargo run -p kplr-cli -- --config .dev/client.json upload ./fixture.bin
cargo run -p kplr-cli -- --config .dev/client.json verify
cargo run -p kplr-cli -- --config .dev/client.json health
cargo run -p kplr-cli -- --config .dev/client.json jobs
cargo run -p kplr-cli -- --config .dev/client.json run
cargo run -p kplr-cli -- --config .dev/client.json diagnostics
```

`health` reports recorded evidence, not a live provider guarantee. `run --watch` is a foreground executor: a closed PWA or sleeping laptop does not run scheduled jobs. Rotation only retires source objects when explicitly requested and after destination readback, catalog publication, independent catalog backup, and complete-file recovery checks.

## Launch the PWA against the same development library

Keep the development service running. In another terminal:

```sh
nix develop --command bash scripts/build-web.sh
python3 scripts/serve-web.py --port 14173
```

For the explicitly isolated test backend, open **http://127.0.0.1:14173/?developer=1** in your laptop browser. Choose **Connect storage → Open a recovery kit**, select `.dev/client.json`, review the loopback endpoints, check the trust box, and open the library. Normal users instead open the plain origin for Google-first onboarding, without the development choices. The PWA and TUI now operate on the same catalog. Do not paste the JSON or vault key into chat/logs. Browser state is memory-only; reload/Lock requires importing the kit again. A phone's `127.0.0.1` is the phone itself: this isolated loopback harness is for local testing, not a phone-accessible hosted service.

## Connect Google Drive through the PWA (experimental)

Normal Connections now offers Google authorization and automatic private app-data discovery. No mandatory recovery-kit import/export, development-store dropdown, Jobs tab or Recovery tab. Library / Connections / Activity are the normal destinations. Start the static PWA as above; no loopback object service is needed for Drive.

The public **kplr web** OAuth client is configured in `web/public-config.json` for `http://127.0.0.1:14173` and `https://kplr.pages.dev`. Google now reports **In production** after the approved Pages deployment and real Branding URLs were configured. Ordinary users do not enter client IDs; site owners configure one once. See [docs/GOOGLE-SETUP.md](docs/GOOGLE-SETUP.md) for verified account setup and remaining approval.

After authorization, kplr discovers `kplr-bootstrap-v1.json` in Google's hidden `appDataFolder`, storing an **unencrypted but private** library key and native IDs as explicitly chosen. It creates this record on first use and verifies write safety before catalog writes. Non-secret connection preferences are remembered in IndexedDB; tokens are not persisted. Fresh devices discover the same library without a kit. Same-account encrypted catalog checkpoints refresh automatically after changes; a missing initialized catalog can be restored, while a corrupt present catalog is preserved. This is not independent account-loss recovery.

**Implemented and synthetic-browser-tested, not authenticated Google-certified.** One Drive account, single-copy uploads up to32 MiB; no old-library or arbitrary Drive import, no CLI Drive session integration. Foreground jobs advance while open; closed-app execution is not promised. Continue retaining originals. In-app instructions: `google-drive-setup.html`.

## Build and test

```sh
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --locked -p kplr-cli
python3 crates/kplr-cli/tests/terminal_smoke.py target/debug/kplr
cargo test --locked --manifest-path crates/kplr-legacy/Cargo.toml

# Build the deployable static bundle; output is ignored in Git.
nix develop --command bash scripts/build-web.sh
# Development-only Playwright/axe dependencies, locked; no browser download needed in Nix.
npm ci --ignore-scripts
node web/safety.test.mjs
node web/drive-session.test.mjs
python3 scripts/test-public-assets.py
nix develop --command npx playwright test

# Reproducible native Nix package (no deployment)
nix build --no-link
```

If port 14173 is already serving your preview, run browser tests with `KPLR_TEST_PORT=14174 nix develop --command npx playwright test`; tests do not take over an existing server.

The local-library browser test launches the actual Rust loopback service and exercises PWA upload, CLI listing/recovery, verification, rotation, catalog backup, a missing-piece degraded state, responsive widths, axe checks, offline/reconnect, and shell-only service-worker caching. Four additional Drive scenarios exercise the real WASM engine with intercepted synthetic Google authorization/API responses: prepared-kit completion, exact-byte recovery/reopen/reconnect, cancellation, expiry and unsafe-CAS rejection. Test results are synthetic/local; they do not qualify an authenticated cloud account or a deployed Pages origin.

## Static deployment (approval required)

Wrangler is already available in the development environment. Build first, inspect `dist/`, then only after explicit approval of the selected Cloudflare project run:

```sh
bash scripts/deploy-pages.sh --approved-project YOUR_PROJECT_NAME
```

The script refuses missing/invalid project approval and does not create a project or domain. The user subsequently approved creation of Pages project `kplr` and static deployment at https://kplr.pages.dev; see docs/DEPLOYMENT.md. A Pages deployment still does not provide an always-on job executor. Browser-origin CORS and provider credentials must be qualified separately.

## Interface assets

The PWA is named **kplr**. Its material interface uses the supplied Elementary GTK Dark X NG icons, original brushed-metal/graphite/paper textures, genuine fixed Neuropol X Regular lettering, and self-hosted OFL supporting fonts. `assets/icons/elementary-dark-x/`, `web/fonts/`, and `web/materials/` retain provenance/license notices. Application MIT licensing does not relicense third-party artwork. No Neuropol font software is embedded; see [DESIGN.md](DESIGN.md) and [docs/UI-REDESIGN.md](docs/UI-REDESIGN.md).

## Important boundaries

- Do not read, overwrite, migrate, clean, or delete `/home/kepler/Projects/kplr-archive`, `/home/kepler/.config/kplr`, `/home/kepler/.local/bin/kplr`, or its secrets without explicit approval.
- Approved Google Cloud/OAuth configuration and static Pages deployment were performed. No personal storage credentials reused, no live Drive file upload/deletion/rotation or appData mutation, and no billing attached. Actual Google authorization/readback remains a separate live qualification step.
- Temporary sharing has a Core export boundary that preserves the canonical object; no recipient-facing viewer or verified sharing API is shipped.
- Legacy recovery is bounded, Unix-only, read-only, and synthetic-fixture tested. Personal catalog recovery still requires an approved, stable export and a human-reviewed procedure.
- Provider labels, failure domains, and successful uploads are not proof of independent durability or future recoverability.

Read [docs/DELIVERY.md](docs/DELIVERY.md) for the evidence checklist, [docs/TEST-RESULTS.md](docs/TEST-RESULTS.md) for commands/results, [docs/LEGACY-RECOVERY.md](docs/LEGACY-RECOVERY.md) for the compatibility boundary, and [docs/PROJECT.md](docs/PROJECT.md), [docs/ENGINEERING.md](docs/ENGINEERING.md), [docs/PROVIDERS.md](docs/PROVIDERS.md), [docs/HANDOFF.md](docs/HANDOFF.md), and [docs/COVERAGE-AUDIT.md](docs/COVERAGE-AUDIT.md) for preserved requirements and unresolved decisions.
