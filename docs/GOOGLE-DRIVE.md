# Google Drive connection — active implementation

User selected Google Drive as the first real PWA source. This is an implementation/evidence record, **not a claim that Google Drive is connected or live-verified**.

## Revised normal-user flow (implemented locally, live OAuth setup pending)

User chose private Google `appDataFolder` bootstrap, with an **unencrypted** library key protected by Google/app authorization, not a public file. `drive.appdata` is required in addition to `drive.file`. Bootstrap name `kplr-bootstrap-v1.json`; discovery validates schema, native IDs, key, app markers, space and ETag/readback, exhausts pagination, and refuses conflicting duplicate records. Ambiguous creation reopens the same persisted key. A missing bootstrap while a marked library exists fails closed, never silently creates a replacement key. Local HTTP tests cover these cases; no live Drive storage was touched.

Drive duplicate names are not atomic create-if-absent. Rechecking before/after bootstrap creation detects observed races, but cannot prove linearizable singleton creation under delayed visibility. Conflicts preserve all records and require resolution; seamless automatic conflict resolution is not claimed.

Google Cloud project is now created/API enabled, no billing; see `docs/GOOGLE-SETUP.md` for OAuth Console blocker. Normal onboarding now uses the deployment's `web/public-config.json` client ID, Google authorization, private appData discovery/create, conditional-write check and automatic opening. IndexedDB stores only a non-secret client-ID/connected-before preference, not OAuth tokens or keys. On returning online startup it attempts one no-prompt authorization; Google may require an explicit click. A second fresh browser needs no kit. Initialized bootstrap marker prevents absent primary from being silently recreated as empty.

Normal navigation is Library / Connections; a notification bell opens progress/problems/diagnostics in a panel (Activity page removed per user correction). Foreground due jobs progress automatically while visible/open; manual jobs/recovery and dev/S3/kit setup are retained only with `?developer=1`. Activity shows bounded in-session feedback and optional redacted diagnostics. New appData libraries reserve a same-account catalog checkpoint ID. Normal sessions automatically refresh the authenticated encrypted checkpoint after catalog changes, retry failures while open, and restore an absent initialized primary from that checkpoint. Present corrupt catalogs are never overwritten; both copies missing still fail closed. This repairs metadata loss, NOT Google-account/provider loss. Checkpoint evidence is separate from independent recovery evidence and cannot satisfy source-retirement safeguards. Older bootstraps without a checkpoint ID remain fail-closed pending explicit migration. Existing CLI deep-management controls are unchanged.

Six browser scenarios pass: revised normal cross-device discovery, remembered reload, exact recovery, missing catalog preservation, plus previous five regression scenarios. These still intercept Google, not live verification. Public client ID is now configured after approved Console setup. Ordinary users do not enter it. Google reports In production after approved deployment to https://kplr.pages.dev and real Branding URLs; see `docs/GOOGLE-SETUP.md` and `docs/DEPLOYMENT.md`. Six synthetic browser scenarios and the release build pass; fresh production browser loads app/WASM/GIS with no console errors. Actual app authorization and Drive file/appData mutations have not been performed.

## Delivery increments

1. [x] Core can reserve provider-native object IDs before upload and before durable rotation scheduling. Default local/S3 paths are unchanged. IDs survive retry/restart; unsafe returned keys are rejected. Workspace tests and strict clippy pass.
2. [x] Bounded native/browser Drive adapter with fixed Google origins, redacted errors, scoped kplr objects, stable IDs and fail-closed conditional updates. Eight new local HTTP tests pass, including actual Core multichunk upload/verify/reopen/recovery. Native and WASM-target strict clippy pass. This does not qualify Google live behavior.
3. [x] Reserve a library plan before creating its folder; idempotent same-ID folder creation; thin WASM Drive session/qualification bridge. Nine local Drive HTTP tests now pass; all 59 workspace tests and WASM-target clippy pass.
4. [x] PWA Google authorization, explicit qualification consent, prepare/save-kit/create, fresh-page prepared-kit completion, kit reopening, authorization cancellation and token-expiry handling. Five browser scenarios pass (four synthetic Google/real WASM scenarios plus existing real local-service regression). Google sign-in and API responses were intercepted, not authenticated live.
5. [ ] Actual account-backed disposable readback/conflict tests and real browser-origin checks with user approval.

## Evidence and decisions

- Google Identity Services token model supports user-initiated browser authorization and direct REST/CORS requests without a backend refresh-token store. Use `drive.file`, not broad access to the user's whole Drive. App registration/client ID and consent are required; no existing personal secrets are reused.
- A connection authorizes access to app-created/explicitly selected files. It does not automatically import the old kplr catalog or browse the user's entire Drive.
- Drive v3's current File API does not expose the ETag used by Core's compare-and-swap contract. A read-version-then-unconditional-write sequence is **not** atomic and will not be substituted.
- Drive v2 exposes File ETags; a narrowly isolated v2 conditional media-update path is the candidate, with v3 used where appropriate. Third-party reports are evidence to investigate, not authenticated verification of this implementation. A stale-write rejection/readback qualification test on a fresh disposable object is required before enabling a Drive primary; no unconditional fallback.
- Provider-generated IDs must be reserved before creating blobs and written into rotation checkpoints. Drive permits duplicate names; a name search must not be treated as an atomic create-if-absent primitive.
- Single Google Drive storage is single-copy storage. Multiple folders in one account do not establish independent failure domains; do not manufacture resilience from labels.
- Tokens stay in memory for browser sessions, are not recovery-kit credentials, and expire. Reconnect must obtain a fresh token and validate the same stored library. Vault key recovery is separate from Google sign-in.

## Sources inspected

- Token model: https://developers.google.com/identity/oauth2/web/guides/use-token-model
- Scopes: https://developers.google.com/workspace/drive/api/guides/api-specific-auth
- Upload semantics: https://developers.google.com/workspace/drive/api/guides/manage-uploads
- Drive v2 update: https://developers.google.com/workspace/drive/api/reference/rest/v2/files/update
- Drive v2 insert: https://developers.google.com/workspace/drive/api/reference/rest/v2/files/insert
- ID reservation: https://developers.google.com/workspace/drive/api/reference/rest/v2/files/generateIds
- v3 concurrency concern (secondary report, not authoritative guarantee): https://stackoverflow.com/questions/79865579/is-raceless-optimistic-concurrency-possible-in-google-drive-v3-interface
- Prior narrowly scoped v2 conditional path with reported live tests (secondary): https://github.com/openclaw/gogcli/pull/929

## Adapter behavior now implemented

`DriveConfig` contains only durable folder/catalog/recovery IDs; access tokens enter `DriveStore::new` separately and are not serializable config fields. A fixed Google API origin is used in production (the local override is test-only). Native and browser execution reuse the existing bounded/timeout/no-redirect transport. Metadata is validated against private kplr markers, expected role and parent before mutation. Reads compare metadata ETags around a conditional media read to reject torn versions. File-object writes are immutable; unconditional writes and catalog deletion are rejected.

`qualify()` requires caller/user consent: it creates a fresh probe, verifies duplicate-ID rejection, updates with the current ETag, requires stale ETag rejection with 412 and exact unchanged readback, then deletes only that marked probe. A cleanup failure keeps the gate closed and reports a pending probe. In-session cancellation retains the probe ID for retry; closing the process/browser can leave that small orphan, which must be disclosed by the UI. A successful mock or another project's live report is not our account qualification.

## Browser flow and verified boundary

Choose Google Drive from Connections. Load Google's official GIS script only after clicking; then Authorize opens the Google-hosted account popup. Scope is `drive.file`, with no client secret and no broad Drive access. The public web OAuth client ID must be registered for the actual origin. A new library reserves IDs first; the UI requires a downloaded/confirmed independent key kit before creating its dedicated folder and encrypted catalog. Importing that prepared kit after reload offers an explicit finish-creation option, always using the same IDs/key. Existing kit reopening authenticates/decrypts the catalog before a disposable qualification mutation.

A Drive kit includes the key, public client ID and folder/catalog IDs, never the access token. OAuth tokens stay in memory; expiry stops further session operations and requires authorization again. There is no backend refresh-token service. The service worker never caches Google script/API responses. The first Drive configuration is one provider with single-copy uploads and **no independent catalog recovery copy**; resilient policy selection is disabled. Multiple Drive accounts/mixed-provider placement and native CLI Drive kit consumption are not integrated yet.

`web/google-drive-setup.html` is the in-app setup guide. Tests use intercepted GIS and Google-shaped responses with the actual release WASM: create/save/reload/finish, upload/verify/exact download, token-free export, reopen, rejected authorization, cancelled popup, expiry, and fail-closed stale-write protection. The existing real loopback-service browser scenario still passes. Asset allowlist/provenance tests and JS kit/safety assertions pass. These are not real Google consent, token, CORS, conditional-write or quota verification.

## First authenticated observations

User authorized manual Google consent and narrowly scoped synthetic live testing. Google callback returns a token and all requested scopes; no token values recorded. Discovery list and bootstrap metadata returned200; media download with metadata ETag If-Match returned412. Fix `c43095d` removes conditional media-read header, retains before/after metadata comparison, and leaves exact conditional writes mandatory. Local HTTP/browser fixtures now reject metadata-tagged media GETs to prevent repeating this blind spot.64Rust+7browser tests passed. Live end-to-end upload/readback is still pending user account selection/retry after deployment. No key, bootstrap content or token was printed. Normal-flow failure copy now distinguishes successful OAuth from storage failures instead of implying repeated sign-in repairs them.

Notification bell `0399252` and cached-route tolerance `514a58e` deployed at `e9170b57.kplr.pages.dev`. Stable origin unchanged. A mixed cached shell exposed an old Activity route null access during upgrade; guarded removed views rather than forcing reload during active work.

## Approval boundaries

No OAuth client/project created, no account consent, no credentials inspected, no live uploads/deletions, no deployment. Public documentation requests only. A UI connection check that creates/modifies a disposable object must explain that mutation and require explicit user action. A mock proves request/error behavior, not Google's server guarantees.
