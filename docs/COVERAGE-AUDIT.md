# Conversation-to-handoff coverage audit

This is a retrospective audit of the available planning conversation against the five initial rebuild documents. It records omissions, nuance, and decision provenance; it is not a claim of a verbatim transcript or a live audit of the old code. Read alongside PROJECT.md, ENGINEERING.md, PROVIDERS.md and HANDOFF.md.

## Goal and personal context that must not get lost

- Phone was reported at **96% storage used**, with only **22 MB in trash**. The user wants to keep files, not spend time sorting and deleting them indiscriminately.
- Device: Samsung Android. Storage categories, in descending order reported: videos, images, audio, compressed files, installation files, documents, apps; system/other/trash/Secure Folder were also mentioned.
- Kepler should free device space by storing files externally and retrieving them when wanted. It is not additional Android internal storage, transparent storage for every app, or a full private app-data backup.
- The user normally uses Google Drive and does not want to routinely visit other storage sites, understand their internal object layouts, manually rotate files, or maintain a local mirror.
- The goal expanded from backup into offloading/archival storage: after local removal, remote copies may be the only copies. This raises the safety bar beyond successful upload.
- Free/low-cost usable capacity is a strong priority. No purchased domain and no owned sharing server. Paid providers may remain optional for other open-source users; they were not chosen as a personal spending commitment.
- Sources should remain open to discovery: niche/unconventional hosts are not automatically excluded. Classify by supported capabilities, allowed use and verified retention rather than familiarity.

## References and inspiration

The user meant **Rclone**, not a different cloud aggregator. It is a reference for broad provider compatibility and transfers, not an identical product or selected implementation dependency. Rclone has encryption support; do not describe it as necessarily unencrypted. MultCloud, odrive, Air Explorer and Cryptomator were assistant examples, not selected technologies. No current comparative audit of those tools was completed.

S3 was explained as an object-storage API/service pattern, not inherently free storage. S3-compatible adapters could reduce duplicated provider work, but protocol branding does not prove full conformance or browser compatibility.

## Existing capabilities: evaluate, do not blindly discard or promise

The user wants the rebuild to merge useful legacy functionality with new requirements, prioritizing the new. Legacy items to inspect for continuity include:

- init/provider selection, authentication and reconnection;
- sharding/upload of multiple files and recursive directory inputs;
- optional deletion of each local source only after the defined safe completion conditions;
- list/recover/status workflows and current grouping of stored files;
- provider capacity checks and capacity-aware shard placement;
- integrity hashing, compression, authenticated encryption, erasure coding and legacy Shamir recovery;
- existing delete and incomplete-upload cleanup commands, despite contradictory legacy prohibitions.

This is an evaluation checklist, not a new scope promise that every old flag must be reproduced unchanged. Existing **10 GiB file / 1 GiB chunk** defaults, Linux/macOS-only claims, fixed thresholds/catalog, prompt-every-command rules and native tool choices are historical constraints to reassess, not adopted replacement requirements. Windows support is not decided. NixOS and browser/mobile support are current requirements.

The archive's MIT license/project metadata should be checked before reusing code or publishing new scaffolding. No new licensing decision was made. A new AGENTS.md was discussed but was not created; ENGINEERING.md is the current concise working agreement. No instruction file should claim implementation that does not exist.

## Deploy/setup command intent

The user proposed a command-driven way to build/deploy the PWA with Cloudflare tooling (Wrangler mentioned), while keeping sensitive/non-public material out of the generated static assets. They subsequently clarified that authoritative catalog/state belongs on external sources, not solely on the laptop.

Preserve the **easy CLI-driven setup/deployment** intent. Command names, Wrangler integration, supported credentials and exact provisioning steps are not selected. Building a static PWA does not automatically provision remote state, safely store keys, grant provider API access or schedule rotation.

## Decision provenance: do not turn suggestions into locked architecture

### Explicit user requirements

- Rust; open-source audience; NixOS; colorful, professional, intuitive TUI; use Kitty advantages with portability.
- One CLI and integrated TUI for BOTH existing Kepler files and global health/management.
- Reusable Core for PWA and future integrations; the user calls a future module "thunbar". Do not assume a specific third-party application's identity without confirmation.
- Static Cloudflare-hosted PWA, no React Native for now, no purchased domain.
- External authoritative storage/state; no laptop-only dependency or unnecessary local downloads.
- Hands-off rotation; connect/reconnect providers; useful remote logs and global status.
- Selectable file treatment and Kepler recommendations informed by both personal priority and estimated importance.
- External temporary sharing with provider-owned recipient pages; no custom recipient viewer/server.
- Preserve old project and existing library; rebuild on same repository, separate branch; commit work incrementally.
- No RPIV stages/workflows. Public provider checks only were authorized in this conversation.

### Useful engineering recommendations, not yet finalized user choices

- Reed–Solomon as baseline rather than rewriting coding algorithms.
- Named policy tiers, numerical trust scores, exact object schema and type names.
- Workspace crate boundaries, dynamic plugin system, daemon, FFI, IPC or specific scheduler.
- Specific rotation executor, remote catalog database/serialization, write coordination and key-recovery design.
- Specific first milestone/provider subset and whether each format is supported in the first release.
- Encryption enabled by default, precise redundancy profiles, metadata padding or key secret-sharing.
- Automatic local deletion UI/command behavior beyond preserving safe explicit legacy behavior.
- Browser media playback and document editing scope: user wants access through Kepler, but no editor suite was specified. Generic type icons suffice for listings; recipient viewing remains an external service requirement.

### Rejected or corrected directions

- Provider-native players/galleries/editors as the reason to disable encryption.
- Custom scrambling/permutation or steganography as a storage-capacity gain.
- Silent destructive conversion, extension disguises, or indefinite retention evasion as reliability mechanisms.
- A laptop-authoritative catalog, mandatory laptop uptime for phone use, or treating Core as inherently a central hosted server.
- A separate custom sharing site, paid domain, recipient account system, DRM or impossible anti-copy guarantee.
- A general-purpose laptop file explorer as the purpose of this TUI.
- Blindly enforcing stale AGENTS.md prohibitions or assuming every legacy requirement is bad.

## Small-fire and risk index

| Concern | Evidence/state | Where it is carried forward |
|---|---|---|
| Existing files might be only copies | User offloading goal; live legacy library exists | HANDOFF inventory; ENGINEERING archive safety |
| Missing catalog fragment | XMWF listing showed 68/69, no live verification | HANDOFF; do not claim confirmed loss |
| Catalog and credentials outside repo | ~/.config/kplr paths; eight credential filenames | HANDOFF; do not overwrite or commit |
| Extra tool sessions may exist | MEGAcmd may store its own state | HANDOFF; inventory is not exhaustive |
| Dirty archive and 12 GB tree | Source/submodule/untracked state preserved | HANDOFF; never cargo-clean/reset blindly |
| Branch has unrelated root history | Orphan rebuild, old main preserved | README/HANDOFF; deliberate later promotion |
| Browser data bytes versus permanent downloads | Content still transfers; caching possible | PROJECT remote-first section |
| PWA cannot schedule while closed | Always-on executor unresolved | ENGINEERING architecture decisions |
| 1 GiB processing can exceed mobile memory | Multiple crypto/coding buffers | ENGINEERING core tests |
| Provider ping is not recovery proof | Fragment count and upload success insufficient | PROJECT/ENGINEERING |
| Catalog/key bootstrap circularity | Need external recovery route | PROJECT/ENGINEERING |
| Remote concurrent writers | Not designed yet | ENGINEERING decisions/tests |
| Rotation may crash between stages | Need durable progress, idempotency, safe publication | PROJECT/ENGINEERING |
| Logs can leak sensitive data | Exclude credentials, signed links, content and unnecessary filenames | PROJECT/ENGINEERING |
| Free account inactivity | Filen/Koofr/MEGA/Dropbox semantics differ | PROVIDERS; API activity not automatically login |
| Free-tier spending | R2/B2 not necessarily hard-capped | PROVIDERS; account verification outstanding |
| API CORS is not marketing CORS | No live browser conformance | ENGINEERING/PROVIDERS |
| Plaintext/metadata visibility | Encryption before upload; protect catalog appropriately | PROJECT/ENGINEERING |
| PWA supply-chain/deployment compromise | Cloudflare protections do not eliminate malicious client code | Security clarification below |
| Temp links expire but recipients keep copies | User explicitly accepts | PROJECT sharing section |
| Sharing API exists but no actual previews | None fully cleared | PROVIDERS |
| Shared infrastructure | storage.to reportedly R2-backed; not independent by assumption | PROVIDERS |
| Report inaccuracies and changing docs | Invalid JSON, broad verification claims, GB/GiB, CDNZero docs changed | PROVIDERS |

## Security and privacy clarification

The user accepted a pragmatic personal Cloudflare PWA, not endless security objections. Nevertheless:
- Client-side encryption prevents providers reading plaintext only if implementation and key handling are sound.
- A compromised deployment/dependency/account could serve malicious JavaScript; Cloudflare hosting does not mathematically remove that risk.
- Provider sees sizes, timing, account/network information and object counts even when contents/names are encrypted. No anonymous/traffic-analysis privacy promise was made.
- EXIF stripping or renamed objects may reduce metadata exposure but must not silently alter an archival original. Derivatives require explicit treatment.
- A fresh nonce changes ciphertext without needing filler, but AES-GCM must never reuse a nonce with the same key. Metadata obfuscation is not durability.
- Maintain proportionate protection and scoped authentication; do not use these caveats to force a custom server or native app contrary to requirements.

## Provider follow-up additions

The earlier Perplexity report claimed Nextcloud compatibility, Filebase pinning/IPFS behaviors, Storj corporate changes, Bunny S3 details, future Dropbox inactivity changes and rich sharing features. Only the explicitly marked public checks in PROVIDERS.md were independently performed; the rest remain leads, not guarantees.

Additional discovery request output should be strict JSON with plain URL strings, a substantive **reason** property, claim-level evidence and dates, explicit unknowns, actual base-versus-referral/trial allowances, and role classification. Exclude known providers from the main new-discovery results; separate self-hosted software from hosted capacity. No raw Perplexity output or full transcript was saved in this repository.

Public check failures must remain in the record: storage.to 403, tmpfile.link reset/fetch failure, Wormhole FAQ 502, Gofile JS shell. They are environment-specific observations, not service-death declarations. Catbox account uploads being described as permanent is not an SLA. Public encrypted copies can be useful where allowed; critical recoverability still needs qualified independent copies.

## Audit outcome and boundaries

The initial handoff covered the core direction and most operational risks. This addendum fills omitted personal constraints, Rclone context, setup intent, legacy continuity checklist and explicit decision provenance, plus a navigable risk index.

No new feature implementation or account-backed test was authorized by this audit. The next agent should act on the handoff rather than reopen the entire brainstorming process, asking only concrete unresolved decisions that gate implementation.
