# Rebuild delivery checklist

Status is evidence, not aspiration. Started from clean `231366f` on `rebuild`.

## Delivery gates

- [x] Read all six handoff documents; fetch and verify branch; preserve archive and personal state.
- [ ] Reproducible Rust workspace, pinned Nix/dev tools, isolated namespaces.
- [ ] Shared Core: encrypted catalog, authenticated chunk encryption, integrity, 2+1 Reed–Solomon and single-copy policy, exact-byte recovery.
- [ ] Object-store boundary: conditional catalog updates, loopback test service, supported remote protocol with meaningful errors.
- [ ] Durable rotation scheduler/executor: copy, verify, publish, retire; interruption/retry tests.
- [ ] Core health, bounded redacted events, diagnostic export, independent catalog recovery copy.
- [ ] Native CLI and integrated TUI: library/providers/jobs/health/logs, search, keyboard navigation, recovery.
- [ ] Static mobile PWA using real Rust Core/WASM: connection, upload, browse, recovery, policies, health/jobs, offline/reconnect.
- [ ] Temporary export boundary without changing canonical content; live service qualification separately labeled.
- [ ] Legacy synthetic compatibility checks and explicit non-destructive recovery instructions.
- [ ] Formatting, build, clippy, core/integration/browser/TUI tests; actual launch and responsive review.
- [ ] Independent safety review, fresh-start documentation, commit and fast-forward push.

## Approval-dependent, not silently complete

- Live provider accounts, credentials, test uploads and actual Pages-origin CORS.
- Deployment/project creation, billable resources, account settings.
- Always-on executor hosting. Local `run`/`watch` executor works only while running.
- Legacy personal-data inspection/recovery/migration and retiring any old copy.
- External temporary-sharing provider conformance and recipient preview verification.

## Working record

Initial subagents failed authentication without changes. Retrying with explicitly selected session model. No existing secrets, installed CLI, or personal catalog opened. No remote mutations performed.
