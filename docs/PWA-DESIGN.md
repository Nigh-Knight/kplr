# PWA surface

## Active replacement direction

The user rejected the initial minimalist look. `docs/UI-REDESIGN.md` is the authoritative material contract: sculpted graphite, brushed metal, inset portholes, actual Elementary GTK Dark X NG icons, tactile file records, lowercase kplr. Latest references/constraints override the historical contract below. Design seed `seed:52925f115ac773a9` was run; user-pinned direction overrides alternatives. Darkroom-sheet and boarding-pass challengers were declined as visual worlds; their useful disciplines are quiet text zones and stable state hierarchy, not their motifs. Neuropol X Regular fixed phrase artwork is used under desktop EULA 2.2; the font is not embedded. Dynamic type uses licensed self-hosted Rajdhani/Michroma.

## Historical initial implementation (superseded visual direction)

Mode: Operate. Target: `web/index.html`. A mobile-first file library backed by the shared Rust engine; this is an operating interface, not a marketing page or simulated desktop.

## Direction contract

**THESIS:** Put the next safe file action beside its evidence. Refuse ornamental dashboards, invented files, and success-colored guesses.

**OWN-WORLD:** OLED-black canvas; a solid blue-violet navigation rail, mint action surfaces, amber uncertainty, soft-gray file rows. System sans, compact folder/document SVGs with a restrained elementary/XFCE influence. Familiar native form controls, not desktop-window costumes.

**STORY:** Start with no library. Connect an existing recovery kit or explicitly create an isolated development/S3 vault. Keep originals, save the recovery kit independently, then upload, inspect, verify and recover exact bytes.

**FIRST VIEWPORT:** Desktop: narrow left rail, library heading and upload action, evidence notice, search above file rows. Phone: compact wordmark/status, the same work column, four fixed bottom destinations. First-start uses one open welcome area, not empty KPI cards.

**FORM:** Brief-pinned library-first working surface, code-led; parent session owns the already-run concept seed and reference. Signature interaction: a file row opens an evidence sheet where policy, placement and last verification sit immediately above recovery/verification actions. A short sheet entrance is the sole authored motion; reduced-motion users get none.

**FINISH:** unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance

## Implementation boundaries

- Credentials and key remain in JavaScript/WASM memory; no local/session storage. Reload or Lock discards the session. Recovery kits are explicit plaintext-secret downloads.
- The service worker allowlists only shell files and generated WASM runtime assets. No remote request, config, file bytes, arbitrary same-origin response, or user content enters Cache Storage.
- No file preview, HTML rendering, sharing recipient viewer, external font, or external imagery. Recovered bytes are downloaded explicitly as `application/octet-stream` with a sanitized filename.
- Health is timestamped evidence, never deletion permission. Local development storage has simulated failure domains. Live S3 conformance remains pending, regardless of a successful catalog read.
- Browser operations are foreground-only and whole-file uploads are capped at 32 MiB. Job execution is an explicit bounded progression pass, not a closed-browser scheduler.

## Validation handoff

Implementation validation completed against actual Core `a761586` and Transport `c63d7b3` in an ephemeral workspace inside this worktree (root Cargo files untouched): release WASM link and target clippy `-D warnings` passed. The wrapper selects `instant/wasm-bindgen` to fix the real release-link undefined `now` failure missed by `cargo check`. Generated bindings use wasm-bindgen 0.2.130 and remain ignored.

`node web/safety.test.mjs` checks endpoint/configuration boundaries, sanitized download names, secret-safe errors, stale evidence, and service-worker allowlisting. JavaScript syntax and diff whitespace checks passed.

Browser interaction tests used the real compiled Rust engine with an explicitly synthetic, intercepted in-memory HTTP object store (not an authenticated provider or independent durability evidence). Passed: empty create; encrypted resilient upload; unknown after upload; actual verify; byte-exact explicit download with hostile filename sanitized; rename; safe retained-source rotation through complete; catalog backup; diagnostics without test filename; recovery-kit download; lock; kit endpoint preview/reconnect; offline/reconnect; zero local/session-storage entries. Desktop 1440 and mobile 390 layouts, details focus containment and Escape, and horizontal overflow were checked. The mechanical detector found only bottom-nav labels below 11px; corrected to 11.2px.

A bounded independent general-purpose finish review substituted for the unavailable specialized reviewer type. It found two recovery-kit safeguards: download initiation must not count as preservation, and replacing an unconfirmed session needs a warning. Both were fixed and browser-checked. Its scoped verdict pass scored both resolved; it did not certify all behavior or real S3. Saving is a user attestation, not automatic verification of a downloaded kit.

Root integration still owns current-Core replay with transient retries, CLI dev-server end-to-end tests, live-provider approval/conformance, real-device PWA installation and PNG icons if required, and final DESIGN.md/design-system documentation outside this agent's write boundary. `next_retry_ms` is shown when supplied. Required static build files include `safety.js`, `icon.svg`, and `icons/ui.svg` in addition to the usual index/app/styles/manifest/sw files. Bump the service-worker release cache key when shell or WASM assets change. SVG icons are locally authored; no imagery/tool billing.
