# Continuation: functional Google Drive integration

## User request and constraints

User paused visual polish. Deliver actual PWA source connection/usefulness, empirical testing, and small tested commits pushed immediately. Selected Google Drive first. One kplr binary retains CLI+tui. No RPIV. Never personal catalog/config/secrets, archive mutation, installed CLI, account writes/consent/deployment/billing without approval. New agents must explicitly use llamport/codex/gpt-6-astra; past reviews failed402, do not retry billing failures.

## Current committed/pushed state

- f7b94d8 material UI; 6fd326d one binary decision.
- 603f916 Core allocate_key(suggested), native IDs persisted before upload/rotation; retry/restart test.
- e7b5f0b Drive adapter: fixed www.googleapis.com, reuse bounded HTTP/Fetch60s/no redirects, v2 ETags, private kplr markers/parent/role, duplicate-ID create, exact IfMatch conditional writes, metadata-media-metadata torn-read rejection. Write gate only after fresh disposable probe duplicate409/current-update/stale412/readback/cleanup. Probe cleanup failure keeps gate closed.
- 333a7c7 reserve folder/catalog IDs before creation; idempotent marked-folder creation; WASM plan/from_drive/create_folder/qualify/probe_pending bridge.
- af372c9 PWA Google connection, user-click GIS load/auth drive.file only, token memory only, explicit test-write consent, prepare/download-confirm key kit BEFORE folder/catalog creation, fresh-page prepared-kit finishing, existing-kit open. Single Drive single-copy only; no independent backup, no legacy import.
- 506c711 rejected401 clears browser authorization, disables uploads until reauthorization+kit reopen; prepared-plan type switching warning, no silent key discard.

## Current work

Updating README/DELIVERY/TEST-RESULTS/INTERFACES/this checkpoint to reflect shipped Drive path, counts and human setup. Verify git status and commit docs after checks. No further UI styling.

## Validation completed

59 workspace tests: Core1crypto+12storage, transport26 including9 Drive real-local-HTTP fixtures, CLI18unit+2binary. Native strictclippy and WASM-target strictclippy pass; release WASM static build pass. JS safety and Drive kit tests pass. 3 asset integrity/cache/provenance tests pass. 5 Playwright scenarios pass: old real dev-service/Core cross-client flow plus four real-WASM synthetic Google tests (create/kit/reload finish/upload/exact recovery/export/reopen/token rejection reauth; cancellation; expiry; ignored stale-CAS refusal). Drive GIS/API calls intercepted, NOT live. Final `/tmp/kplr-drive-reconnect.log` 5passed. Current96-asset bundle~2.38MB. Port14173 already occupied by python preview pid849516 parent849400; did NOT stop it. Tests use `KPLR_TEST_PORT=14174`; test server stops itself. Dev fixture data cleaned.

## Human/live boundary

No Google project/client created, consent performed, secrets reused, live uploads/deletions or deployment. Need human OAuth web client ID registered for exact origin (e.g http://127.0.0.1:14173), Drive API enabled, testing consent user configured. Guide `web/google-drive-setup.html`, evidence `docs/GOOGLE-DRIVE.md`. Actual GIS behavior/CSP/CORS/v2 CAS must be qualified with approved disposable account data. Do not call local fixture pass Google certification. If actual v2 CAS probe fails, writes stay blocked; no unconditional fallback.

## Limitations/next practical work

- Drive PWA first connection one account/single copy, no independent catalog recovery; native CLI Drive kit usage/mixed providers not integrated.
- 32MiB whole-file cap remains. Large-file bounded-memory streaming is next substantial work after live connection qualification, not simply raising cap.
- No capacity discovery, broad provider auth, always-on executor, live temporary sharing, old personal library import/migration.
- Core standalone external-consumer/package demonstration still pending.
- Independent broad safety review incomplete due prior service billing errors.
- Key loss cannot be fixed by Google sign-in. Closing failed qualification may orphan only a fresh probe; UI warns. Prepared kit can finish creation after reload using same IDs/key.

## Next action

Finish docs commit, run final syntax/asset/native checks if needed, push. Then give clear setup/testing instructions and request only public OAuth client configuration/live disposable-test approval when required; do not read old secrets. Continue independent functional work if user is unavailable without pretending account integration is verified.
