# Importance scale and loss inventory — user direction

User requests a continuous importance scale instead of Ordinary/Important/Unique, durable knowledge of what was uploaded even if content is lost, and honest current loss exposure. Pending implementation; do not claim these features shipped.

## Proposed bounded increment

Use a validated integer0–100 preference, with clear endpoint labels and keyboard-accessible slider plus number feedback. Preserve older catalog enum values with an explicit documented migration mapping; never silently reinterpret confidentiality, replaceability, redundancy or placement. Low importance must not authorize deletion or imply inability to recover: availability depends on stored pieces and protection, not the score. Recommendations explain tradeoffs; policy changes remain user-controlled.

The existing encrypted catalog already retains FileRecord names, byte sizes, SHA256, policy, placement and verification evidence after shard loss. Same-account encrypted catalog checkpoints protect one copy of this inventory. Surface an inventory/loss view or export: what was stored, when last checked, recoverable/degraded/unrecoverable/unknown, and optional user-entered source/reference. A hash identifies exact bytes but cannot reconstruct them or automatically locate them online. Never download replacements or fetch arbitrary source URLs without user action and validation.

Do not enlarge the private UNENCRYPTED bootstrap into a filename ledger. Its job is key/library bootstrap; metadata belongs in the encrypted catalog and protected recovery copies. Google appDataFolder is provider-specific; other providers need capability-based metadata placement. Source inventory must not expose keys/private listings in logs or diagnostic exports. No personal fixtures.

Report measured counts and bytes by current verification category, with timestamps and unknown/stale coverage. '20% currently unrecoverable' is not '20% chance of future loss'. Future probabilities need evidenced provider failure/correlation assumptions not available today. Single account is not independent protection.

## Mathematical image recipe idea

User supplied Desmos drawing and screenshots of procedural images cited at https://yourstory.com/2025/01/images-created-using-mathematical-equations. Visual inspection shows authored equation-rendered artwork. This is forward procedural generation, not proof of a general exact raster-to-small-function inverse.

A lossless recipe can always encode pixel/file data, but no universal converter can guarantee a smaller representation for arbitrary input. Exact reproduction requires complete information, rendering specification/dependencies and often the original encoded-file metadata. Vector tracing/curve fitting and learned/procedural approximations can be useful lossy derivatives; must never be represented as byte-exact recovery. Preserve original SVG/Desmos/source recipes when provided and store them as ordinary protected files; do not generate sensitive content previews or send private images to third-party services. Research optional local derivatives separately from v1 storage/recovery work. No converter implemented or measured yet.
