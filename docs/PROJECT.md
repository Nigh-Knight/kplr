# Product requirements and decisions

## Authority and purpose

This document captures the user's current direction from the planning conversation. It is not a claim that functionality exists. Precedence:

1. Current explicit user requirements and corrections.
2. Preservation and recoverability of existing stored files.
3. Useful legacy behavior and ideas.
4. Old architecture choices only where they still fit.

The user requested a clean rebuild after multiple development iterations left inconsistent documentation and an untrusted old AGENTS.md. Age or model authorship alone does not establish a defect. The new system must be coherent and tested, not merely rewritten.

## Core experience

Users operate Kepler rather than each provider's website. Providers supply storage and APIs; their native players, galleries, editors, and dashboards are not part of normal use.

Normal service: provider servers → provider application → user.
Kepler: provider servers → provider API/adapter → shared Kepler behavior → PWA or CLI/TUI → user.

Core is reusable technology, not necessarily a central deployed server. Do not confuse a library, running instance, interface module, provider account, or automation executor.

### Interfaces

**PWA**
- Personal mobile use first, but designed for an open-source audience.
- Static hosting on Cloudflare Pages, with its free address; no purchased domain.
- Connect/reconnect sources, browse/manage the remote library, upload and retrieve/open files through Kepler, inspect useful warnings, initiate temporary sharing.
- Generic file-type icons and catalog metadata are sufficient for listing. The user does not require generated content thumbnails before opening a file.
- Opening media through Kepler may require decryption/reconstruction; do not rely on a provider player. Rich media playback/document editing was discussed as a direction, not a fully scoped first-release editor suite.
- No React Native/native Android app for now. No unrestricted app-data, Secure Folder, or filesystem access assumptions. Selected-file uploads are the feasible starting point.

**CLI and integrated TUI**
- Same `kplr` entry point, with non-interactive commands useful for scripting.
- Library view explores files already in Kepler, not a general laptop file manager.
- Management view covers every registered/observable module instance, provider, task, problem, and recovery state.
- Cross-link file problems to affected providers/jobs, and provider failures to affected files.
- Logs, connection/reconnection, capacity, pending/failed rotations, stale checks, and actionable diagnostics.
- "God view" means comprehensive observable system status, not omniscience: unavailable or stale clients must be marked unknown/stale.

**TUI quality**
- Colorful, intuitive, consistent, polished to the usability standard expected of a professional website.
- Keyboard-first, discoverable contextual actions, responsive terminal resizing, optional mouse interaction, clear feedback and safe destructive confirmations.
- Color is accompanied by text/symbols; readable accessible palettes and terminal-theme awareness.
- Kitty is the user's preferred terminal: use helpful capabilities where appropriate, with fallbacks for other terminals. Generic icons suffice; images are not a requirement.
- NixOS is a first-class development/usage target. Do not assume FHS library locations or globally installed native dependencies.

## Remote-first state and retrieval

- File objects/fragments, authoritative catalog, policies, durable task state and logs reside on external sources.
- Laptop CLI is a control terminal, not the sole catalog/file host. Phone use must not require the laptop to stay awake.
- No persistent complete local library by default. Metadata-first browsing and on-demand reads; stream or use ranges when supported.
- Viewing content necessarily transfers bytes. "No download" means no unnecessary full-file retrieval or permanent save, not zero network traffic.
- Memory buffers, browser caches, optional local credentials and recoverable temporary task buffering need an explicit design; do not promise zero disk use without implementing/testing it.
- Remote catalog synchronization, concurrent writers, recovery bootstrap, versioning/conflicts, and independent recovery copies remain architecture decisions.

## File protection and policy

Separate confidentiality, redundancy, and placement:
- Confidentiality: standard authenticated encryption, not full-file Shamir or custom byte scrambling.
- Redundancy: efficient erasure coding or copies where appropriate.
- Placement: available capacity, provider capabilities, trust, retention, and independent failure domains.

The user wants selectable treatment by file importance, privacy, and replaceability. They explicitly do not require every file to be encrypted or fragmented. Encryption can be a safe default, but user overrides and their implications must be explicit. Encryption adds little space overhead; redundancy is the significant multiplier.

Recommendations are welcomed; user decisions override estimates. Candidate factors: unique versus replaceable, sensitivity, consequences of loss, file size, existing copies. File extension alone cannot reliably determine privacy or sentimental value. No silent upload to public/unreliable destinations. Do not invent a complex scoring/AI-classification system before it is needed.

Examples of policy intents (not locked config schema):
- Unique/private media: encrypted and resilient on appropriate backends.
- Private but replaceable: encrypted with lower redundancy.
- Non-sensitive replaceable downloads: ordinary or encrypted single-copy storage.
- Disposable/temporary transfers: expiring services, clearly marked.

### Algorithms and transformations

- Existing new-upload code already uses Reed–Solomon; retain it as a baseline to assess, not an automatic rewrite target.
- 5-of-7 erasure coding has about 1.4× payload storage overhead before envelopes/padding. It is not full-file Shamir's roughly 7× sharing cost.
- Erasure coding is not encryption. Full-file Shamir is not required for privacy; sharing small keys is an optional technique, not a requirement.
- A secret permutation preserves byte frequencies, adds complexity, and is not a replacement for authenticated encryption.
- AES-GCM legacy envelope adds a 12-byte nonce and 16-byte authentication tag per encryption operation. Nonce uniqueness under a key is mandatory.
- Compression usually helps little with already compressed media/archives. Measure benefits; do not promise large savings.
- Legitimate conversion (DOCX→PDF/TXT, media transcoding) is acceptable if explicitly chosen. It creates a derivative and can lose editability, metadata, formatting or quality. Never silently call it a byte-exact backup.
- Renaming extensions is not conversion.
- Steganography/polyglots do not create free capacity; they often add overhead and can be destroyed by host transformations. Not a core storage strategy or a way to evade restrictions.

## Provider lifecycle and automated rotation

- Fixed seven-provider/every-file-everywhere rules are legacy, not requirements for the rebuild.
- Support extensible adapters/capability discovery; do not assume every provider has the same methods or trust level.
- Unequal account capacities and correlated infrastructure must inform placement. Multiple shards/accounts on one failure domain are not independent resilience.
- User wants hands-off automatic rotation/migration, not reminders to manually move files.
- Safe transition: create destination → readback/integrity verify → durably publish new placement → retire old copy only when safe. Preserve recoverability across failures and restarts.
- Temporary capacity is not archival capacity. Expiry deadlines and supported permitted migration can be managed; do not base retention on disguising repeats, artificial traffic, account farming or policy evasion.
- An executor must be alive for unattended work. A closed static PWA cannot reliably schedule it. Executor placement, credentials, costs, and transfer limits are unresolved; do not silently require a laptop daemon or paid server.

## Logs, health, and recoverability

- Record useful operation failures and context, with remote retrievability from the CLI.
- Never log passphrases, tokens, keys, signed URLs, plaintext content, or unnecessary personal filenames.
- Bounded retention; preserve diagnostic information when a destination is temporarily unavailable without making a laptop authoritative.
- Durable operation journal/checkpoints are distinct from human-readable logs; operations must recover safely after interruption.
- Health includes reachability, authorization, quota, task execution freshness, actual object availability and recoverability, catalog recovery-copy health, and migration deadlines.
- Show timestamps and stale/unknown states. Ping success or catalog fragment counts are not verified recoverability.
- Never label local deletion "safe" just because upload returned success. Define and test the conditions, including catalog/key recovery.

## Temporary sharing — explicit boundary

User explicitly rejected building a recipient-facing viewer, share server, gallery, purchased domain, or custom DRM.

Flow: read canonical encrypted storage → reconstruct/decrypt temporarily → upload explicit export to third-party sharing API → return provider link → provider expiry/deletion.

Canonical stored file stays unchanged; no delete/decrypt/re-encrypt cycle is needed. Sharing service can read a plaintext export unless it supplies a separately verified E2EE flow. This must be clear to the user.

Prefer supported APIs with existing recipient pages and previews. Verify API upload, actual preview formats, expiry, deletion, CORS and file limits separately. No stable API has been established for Wormhole.app; Fliko has no established public developer API. storage.to remains a candidate, not cleared.

No-download-button viewing cannot prevent saving/capture. User accepts that trusted recipients can keep copies. Expiration removes future access, not recipients' copies. Do not keep revisiting this accepted limitation as a blocker.

## Future and scope control

- Rust Core supports future PWA, terminal, desktop, file-manager integrations without duplicated storage policy.
- Legacy backlog mentions workspace split, daemon/IPC, FFI and dynamic plugins. These are possible approaches, not all approved deliverables. Desktop shared-library plugins do not run in a browser.
- Build a coherent first vertical slice before implementing every researched provider or future integration.
- Do not import old prohibitions such as exactly five commands, fixed thresholds, CLI-only forever, or no diagnostics. Current directions supersede them.
- Keep new ideas separate from accepted requirements. Do not silently turn every conversational example into a feature commitment.
