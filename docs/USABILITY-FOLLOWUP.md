# Usability follow-up — implemented versus remaining

User prioritizes normal nontechnical use, prominent transfer feedback, fewer reconnects, stackable accounts and readable support reporting. Image reconstruction is deferred; never promise a reduced derivative prevents exact-file loss.

## Implemented and empirically checked

- `35b2544`: foreground modal for every operation, large indeterminate progress/stage, elapsed seconds, keep-open guidance, red cancellation, best-effort screen wake lock. Cannot disable Android Home/Recents/Back. Cooperative cancellation waits for current request, skips later files/job passes and reconciles catalog; does NOT promise rollback of sent writes. Slow-upload browser test proves first sent file may remain and second is skipped.
- `732e7ea`: removed automatic no-user-gesture token request on returning startup. This eliminates the automatic popup-blocked error, not the need for fresh authorization after reload. Renamed Lock to End session; forgets memory only, leaves cloud library and remembered preference.
- `71c5b3e`: importance validated0–100; old Ordinary/Important/Unique deserialize25/65/100. New serializer writes numbers, so older application binaries that only accept enums cannot read updated catalogs; update clients together. Replaceability stays independent at all values, suggested below40. No auto deletion/policy weakening.
- `75289db`: original theme red process-stop X for cancellation/close/dismiss, original network-wired Connections instead of another folder, original dialog-ok checkmarks overflow accessible native checkbox bounds. Supplied xfce4-notifyd artwork is a notification speech bubble, NOT a literal bell. User's exact theme bell pictogram remains unresolved; no falsely attributed homemade symbol. Individual in-session notices dismissible.
- `2762443`: downloaded releases automatically activate/reload only after all same-origin app windows explicitly report safe; unresponsive/old/busy tabs veto. Real worker-version test proves waiting while a second tab vetoes, automatic reload after it closes and preserved IndexedDB. Closed PWA is not an always-running update service.
- `ddf616f`: readable normal diagnostic counts, encrypted durable report summaries (last20), CLI `logs`/`logs --json` reads library events and reports. Reports contain no filename/content/token/providerURL/free-form error input. Core report retention/redaction test; browser readable/save test.

Latest checks:66 workspace tests (Core16,transport30,CLI20), strictclippy pass;9browser scenarios pass;3asset tests pass; release WASM build107allowlisted assets~2.64MB. Latest deployment012cb45d.kplr.pages.dev, stable https://kplr.pages.dev. All increments committed/pushed. No uploaded personal image opened or used in tests.

## Follow-up corrections after user retest

- `8e24816`: strict importance threshold: at50+ UI hides/clears replaceable; Core rejects new uploads with contradictory policy. Older catalog records remain readable.50+ means not replaceable;80+ adds recommendation for independent protection, never silently creates unavailable redundancy. Normal Refresh/End session removed; catalog auto-refreshes foreground/online/return when idle and no dialog.
- `a8b7a26`: first-installed uncontrolled window could auto-activate worker without controllerchange and never reload. Added explicit activated-worker observation and safe-upgrade acknowledgement; conditional client claim only after all tabs safe.10browser scenarios pass, including this missing path. Real production pre-fix observer failed (confirming user report); fixed observer left open then actual second deployment auto-reloaded without a button click after update discovery. Release `2026-12-07.2`, source `59d5612`, deployment `da1a52da.kplr.pages.dev`. Browser/background can defer discovery; not proof of every phone configuration.
-67Rust tests now pass (Core17,transport30,CLI20). Repeated Google sign-in remains an actual unfinished requirement; no durable refresh/session backend provisioned. Browser token memory loss on close is not fixed by client preference persistence.

## Not completed / do not misrepresent

1. **Stay connected:** GIS browser token flow has no durable refresh token. Current device remembers public clientID only, not OAuth tokens/keys. Need approved server authorization-code/session/refresh-token custody design for automatic renewal; cannot fix by localStorage or suppressing prompts. Google revocation can still require interaction.
2. **Multiple Google storage accounts:** not implemented. Need primary verified Google subject/library anchor, separate provider-instance identity, exact account isolation, multiple token lifecycles, persisted encrypted connection registry, capability/independence checks and migrations. Current engine can use multiple ObjectStores but UI config is one Drive instance. Do not present 'switch account' as 'add storage'.
3. **Developer report inbox:** not configured. Save report currently means save to THIS encrypted library, not send to developer. A developer's CLI cannot read a user's library without authorization. Need explicit report destination, recipient authentication, consent, retention, abuse limits and retrieval; no silent exfiltration. Native Google session support also pending.
4. **Actual transfer percentage:** modal is indeterminate/stage+elapsed, not fabricated byte%. Real byte/chunk progress needs Core/provider callback plumbing. Current file limit32MiB; large-file streaming pending.
5. **Live provider result:** real Google authorization/scopes succeeded; observed metadata/media ETag incompatibility corrected c43095d. Full authenticated upload/readback/qualification not certified yet. Keep original files.
6. Importance does not estimate future-loss probability. Inventory records persist in encrypted catalog/checkpoints; user-facing loss inventory remains pending.

## Permissions

Install cannot pregrant every permission or authorize popup without a user gesture. Request only needed permissions at use: OAuth on click, file chooser on upload, wake lock best effort during active work. No notification OS permission needed for in-app notices. Do not trap users by claiming system navigation can be disabled.
