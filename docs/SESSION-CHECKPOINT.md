# Rebuild continuation checkpoint

## Constraints

Work on `rebuild`, no RPIV. Preserve archive, installed CLI and personal config/catalog/secrets. No live account mutations, deployment, billing, privilege or old-data recovery without approval. All new agents must explicitly use `llamport/codex/gpt-6-astra`; do not substitute models. A 402 stopped independent review; do not retry billing failures.

## Current verified implementation

- Shared Rust Core with AES-GCM, SHA-256, 2+1 RS/single, CAS encrypted remote catalog, recovery-copy/restore, bounded events/diagnostics, durable rotation and transient backoff. 32 MiB first-release limit, 1 MiB chunks. Canonical temporary-sharing boundary only; no approved live sharing service.
- Native/browser HTTP and S3/SigV4 transport; dev/R2 catalog CAS policy, other S3 blob-only, 60s bounded browser fetch, redirect rejection, redacted errors.
- Actual native CLI/TUI/dev service merged `46c6053`; PWA/WASM merged `d425d92`. Full integration and regressions `1eb7bd5`; legacy formatting/docs `836068b`.
- Safety fixes: missing already-retired objects treated idempotently on retry; concurrent Published transition must not bypass independent recovery catalog backup; both covered in Core regression tests.
- Actual Chromium ↔ Rust service ↔ CLI tests pass. Fixed 320px toolbar overflow and service-worker hash-route offline reload; regressions included.
- Workspace tests49, strict clippy, fmt; TUI PTY standard/Kitty/resize/cleanup; legacy18 tests; release WASM bundle11assets; JS safety tests; real browser flow + axe + widths320/390/768/1440; native `nix build --no-link` all passed.
- Browser test fixture/service are created in temp directories and removed; static server automatically stops after test. Build output `dist/` exists and is ignored.
- Final screenshots under ignored `test-results/` were viewed. Impeccable detector ran once: no regex findings, parsed-page rules not included. Axe checks cover actual browser views, not a complete accessibility certification.

## Remaining work

- Finish final docs/README/HANDOFF/DELIVERY/TEST-RESULTS/DESIGN and exact fresh-start instructions; raise declared workspace MSRV1.85→1.88 because locked deps require it (tested toolchains newer).
- Review docs for incomplete scope: no live provider/CORS, no deployed URL, no always-on hosting, no large-video streaming, no module heartbeat inventory/capacity discovery/full provider auth lifecycle, no live sharing, independent broad review incomplete. Do not call full product finished.
- Commit final verified docs and ordinary fast-forward push `origin/rebuild`. No force/no promotion main.

## Agent status

No implementation agent running. Native/PWA completed. Independent final safety review `0152fc3b-288d-41d` first hit turn limit with no substantive signoff, then 402 on continuation. Do not infer clean review. Initial Core review also failed402. Main session manually reviewed safety paths and fixed empirical regressions.

## Navigation

`README.md` current launch/build instructions; `docs/INTERFACES.md` API contract; `docs/DECISIONS.md`; `docs/LEGACY-RECOVERY.md`; `docs/DELIVERY.md`; `docs/TEST-RESULTS.md`. Preserve original requirements/research documents and historical handoff inventory. Check git status before editing: current documentation updates may be uncommitted.
