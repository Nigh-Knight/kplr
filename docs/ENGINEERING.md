# Engineering boundaries and verification

## Development agreement

- Work directly; user explicitly rejected RPIV workflows for this project. Do not initiate or suggest pipeline stages as a prerequisite.
- Implement in Rust. Select and justify browser/WASM and terminal boundaries rather than assuming all existing Rust dependencies compile for browsers.
- Commit completed, reviewed, verified increments with clear messages. Do not mix unrelated archive changes into rebuild commits.
- Before adding dependencies or major features, explain material trade-offs. Prefer the smallest design that fulfills agreed requirements; do not blindly reuse legacy restrictions.
- Keep code, docs and actual behavior aligned. Mark planned versus implemented behavior explicitly.
- Open-source audience: no hardcoded personal accounts, credentials, origins, machine paths, secrets, provider-specific user quotas or terminal assumptions in shipped functionality.
- Never commit secrets or an actual personal catalog. Diagnostic exports must be sanitized. Initial research documents may include public paths for recovery inventory but never credential contents.
- Maintain a reproducible Nix development environment and pinned dependencies as implementation starts. Document native requirements and browser build tooling.
- Standard Rust checks for implementation increments: consistent toolchain, cargo fmt/check, cargo build, cargo test, cargo clippy. Add appropriate WASM/PWA, integration, and Nix checks as those surfaces exist. Documentation-only commits do not pretend Cargo tests ran.

## Archive safety

Existing remote objects may be the user's only copies. Preserve their catalog, credential files, and a working compatible recovery path.

- Do not initialize the rewrite against the old live state by default.
- Use isolated configuration and test object namespaces, with explicit approval for account-backed tests.
- Do not run init/shard/delete/cleanup/rotation against the legacy library casually.
- No automatic format migration or remote cleanup until compatibility/migration behavior is tested and approved.
- Capture pre-migration inventory and verify byte-exact recovery before retiring old data.
- Existing source and docs are evidence, not a trustworthy specification. Read actual format and recovery code before implementing compatibility.

## Public research versus tests

Use explicit evidence levels:
1. Officially documented claim, dated and linked.
2. Public endpoint reachable from this environment.
3. Authenticated conformance test with approved disposable data.
4. Browser-origin integration test from actual Pages deployment.
5. Resilience/recovery tests under interrupted and missing-object conditions.

Do not call a documentation GET a storage API test. Do not infer API CORS from a marketing-page header, web uploader, or generic REST/S3 label. A 403/502/reset from one environment is not proof of global service failure.

No finite test guarantees future provider retention, business continuity, or account safety. Publish limitations and provide independent recovery paths.

## Account-backed provider conformance suite (not run yet)

Use generated, non-sensitive disposable data and user-approved accounts. Test each supported operation/capability independently:

- Authenticate, refresh, revoke, recover from expired credentials; narrow scopes.
- Upload small binary, empty object if supported, and representative multi-part object.
- Download exact original bytes and compare application SHA-256.
- Do not assume ETag equals MD5, MD5 equals authenticity, or IPFS CID equals raw-file SHA-256.
- Listing, metadata, pagination, quota, read-after-write visibility, deletion verification.
- Range reads and needed response headers, partial transfers and exact-byte reconstruction.
- Interrupt/resume behavior and orphan multipart cleanup without touching unrelated objects.
- Retry/rate-limit behavior without causing traffic abuse; classify permanent and transient failures.
- File/content restrictions, encryption acceptance, preservation versus transcoding.
- Verify free-plan feature gating, real remaining quota, limit behavior, card requirements and spending controls.
- Verify provider retention/activity semantics from terms/support; do not generate fake activity to evade them.
- Browser: actual Pages origin, preflight, methods, exposed checksum/range headers, redirect behavior, OAuth redirect registrations, credentials and logout.
- Delete all test objects created by the suite when safe, and record cleanup failures.

## Core safety tests

- Encrypt/decrypt and reconstruct round trips; wrong key, tampering, truncation, missing/corrupt shards.
- Enforce unique nonces under a key and authenticated metadata design.
- Preserve recovery threshold during every stage of rotation; simulate crashes at each stage.
- Durable catalog updates, concurrency/conflicts, idempotent operations, stale clients.
- Recover catalog and keys after loss of laptop/phone; bootstrap from documented recovery information.
- Credentials lost/revoked/provider gone; avoid one-provider catalog/key lockout.
- Unknown/stale health displayed honestly; logs and operation records contain no secrets.
- Verify local deletion criteria; no source removal on partial success.
- Memory use on real Samsung device: existing 1 GiB chunk size is not a browser default. Account for encryption/coding buffers and concurrent operations.
- Offline network changes, suspended/closed browser, interrupted upload and bounded temporary storage.
- Sharing: canonical data unchanged, explicit plaintext disclosure, export expiry/revocation and recipient previews verified.
- TUI: keyboard/mouse paths, resize/small terminals, Kitty enhancements with fallbacks, readable colors, confirmation/accessibility, empty/loading/error states.

## Unresolved architecture decisions — resolve without restarting brainstorming

1. Always-on rotation executor under the static-PWA/no-owned-server preference. An optional managed runtime might be assessed, but is not yet approved or implemented.
2. Remote catalog authority, synchronization/concurrency, independent recovery and bootstrap secrets.
3. Public-client credentials, OAuth registration/distribution for open source, reconnect flows, secret storage on devices.
4. Native Rust versus browser/WASM provider adapters; some providers need native tools or crypto protocols.
5. Supported legacy formats and verified migration strategy.
6. Minimal first-release policy profiles, coding layouts, processing sizes and placement constraints.
7. First few providers that actually pass conformance and browser checks.
8. Sharing service whose API and recipient previews meet requirements.

A practical first vertical slice is remote catalog + one qualified provider + upload + cross-interface listing + verified recovery, protecting the existing library. This is a suggested sequencing, not permission to drop other accepted requirements.
