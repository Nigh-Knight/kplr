# Implementation decisions

## 001 — Shared engine, not a central service

Rust Core owns encryption, coding, manifests, catalog CAS, recovery, policy, and durable jobs. Native CLI and a WASM wrapper call the same engine. Minimal static HTML/CSS/JS owns browser interaction. A loopback HTTP object service exists **only for isolated development**. Production clients contact configured external object providers directly; no required laptop gateway.

## 002 — Bounded first-release format

Versioned encrypted JSON catalog; opaque randomly named objects; AES-256-GCM with a random 96-bit nonce per envelope and authenticated context; SHA-256 integrity. One MiB chunks, configurable single-copy or 2-data/1-parity Reed–Solomon. Separate confidentiality, redundancy, placement, importance and replaceability fields. Initial whole-file interface capped at 32 MiB to bound browser memory; large-video streaming is explicitly unfinished rather than pretending a 1 GiB mobile buffer is safe.

Recovery uses a generated 256-bit vault key, not a weak passphrase. The initial mandatory recovery-kit/memory-only key design is superseded by decision007 below; no automatic source deletion exists. Native config remains explicitly supplied in an isolated path. No default access to legacy state.

## 003 — Conditional remote state

ObjectStore exposes GET and conditional PUT (create or exact ETag), plus DELETE. Catalog mutations use compare-and-swap; conflicts fail explicitly and preserve unreferenced uploaded objects rather than losing another writer's metadata. Published objects are immutable. Catalog copies on a separate backend are recovery evidence, not another writable primary. Multiple development provider folders are simulated domains, not independent durability.

## 004 — Safe automation boundary

A durable rotation state machine copies verified bytes to a new provider, verifies readback, CAS-publishes new placement, then optionally retires the old object. Each transition is replayable. Failed work retains source and diagnostics; already-retired source objects are idempotently treated as complete on retry, and a concurrent catalog change conflicts before retirement. Native one-shot and watch executors, plus foreground browser execution, use the same Core. Always-on infrastructure is approval-blocked; closed PWA scheduling is not promised.

## 007 — Google-first automatic library bootstrap and ordinary-user PWA

User explicitly chose Google authorization plus `drive.appdata`: a fixed-name, versioned private bootstrap holds an unencrypted 256-bit library key and native library IDs. This trusts Google account/app access controls for key confidentiality, does not claim protection against Google, and removes central service key custody. The key is NOT public/shared, never in URLs/logs/static bundles. Bootstrap discovery must exhaust pagination, validate provenance/schema/identity, and fail closed on conflicting duplicates; a filename is not atomic uniqueness. Browser remembered metadata may use IndexedDB; do not persist access tokens or rely on device storage as sole recovery.

Normal PWA: connect Google → discover/create → library. No mandatory kit import/export, development-store choice, job checkpoint button or catalog-backup chore. Internal jobs remain durable; foreground execution advances automatically with progress, errors go to Activity/notifications. Automatic catalog recovery must preserve snapshots and never overwrite a present unreadable catalog. Account revocation can still require consent; a closed static PWA cannot promise execution. The CLI retains deep management/test controls. Optional legacy/test setup stays in explicit developer mode, not ordinary onboarding.

## 006 — One executable, scriptable CLI plus TUI

Keep one `kplr` executable with explicit non-interactive subcommands and an explicit `kplr tui` mode. CLI commands remain first-class for fast checks, shell scripts, CI, scheduled execution and machine-readable output; users should not need to open the TUI to answer a one-file question. The TUI and CLI must call the same application operations and Core rules. Do not create a separate `kplr-tui` executable yet: it would duplicate configuration, versioning and behavior without adding value.

Future refinement, when repeated orchestration or presentation code justifies it: split the workspace into `kplr-core`, `kplr-transport`, `kplr-app` (shared use cases), `kplr-cli` (argument parsing/output), `kplr-tui` or GUI presentation, and `kplr-wasm`. This is a backlog direction, not a reason to split the current working crate prematurely.

## 005 — Reversible design decisions

Impeccable is installed and loaded. The user's detailed brief explicitly delegates routine decisions and says not to wait for supervision; product capture substitutes that brief for another interview. Operate/code-first surface, black OLED ground, blue-violet navigation and mint positive actions, amber uncertainty, system fonts, generic file icons. No imagery or paid image-generation call needed. Library comes first; health evidence is adjacent to actions, not an ornamental dashboard. Final static assets were rendered and inspected at 320/390/768/1440px; axe checks and the mechanical detector ran. The browser test keeps the 320px width contract executable.
