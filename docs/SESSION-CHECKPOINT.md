# Continuation — Google normal-user library flow

## Current intent and rules

User wants nontechnical Google-first normal use, no Jobs/Recovery/development-store onboarding or mandatory recovery kit. Private unencrypted key in Google hidden appData explicitly approved; no central key backend. Keep CLI/TUI management, internal safety, small tested commits/push. No RPIV, no personal legacy config/secrets/archive/installedCLI access, no billing/deploy without approval. Agents require model llamport/codex/gpt-6-astra; past402 reviews incomplete.

## External Google setup (real account changes)

Approved project kplr-nigh-knight created ACTIVE, number1071133123118, no organization/billing. Drive API enabled. User signed into automation Chrome; Google Console accessible. App branding kplr and support/developer name.of.kepler@gmail.com created, External audience. User explicitly approved Google API Services User Data Policy through ask_user_question before checkbox acceptance. Web client kplr web created for exact http://127.0.0.1:14173. Public client ID in web/public-config.json:1071133123118-4bseotj7funoqvuksdoiiuum3kfridr0.apps.googleusercontent.com. Secret-bearing creation dialog not captured; only public ID extracted, no secret saved. Scopes saved:openid/userinfo.email/userinfo.profile/drive.file/drive.appdata, all shown non-sensitive.

Google retains Testing: Audience Publish app DISABLED pending Branding completion. No actual homepage/privacy-policy/terms URLs or production domain configured; do not fabricate. No test-user list added because user wants public availability. No deployment/public consent approval claim. Browser last at Branding page for project. To proceed public need real approved hosting URLs/privacy statement then inspect publishing/verification requirements. No real app authorization, Drive data, appData writes, files uploads/CAS/readback or deletions yet. CLI credentials isolated .dev/gcloud. Existing local preview python PID849516 port14173 left untouched; browser tests use14174.

## Implemented/pushed increments

-603f916 provider native IDs; e7b5f0b Drive fail-closed CAS adapter;333a7c7 reserved folder setup/WASM;af372c9 kit-era PWA;506c711 reauth;885dc36 docs.
-0a1caa8 approved account setup record/direction.
-8c5b3c2 private appData bootstrap discovery/create with exact key readback, pagination, conflicting duplicate refusal, interrupted-write recovery, missing bootstrap+existing library guard. Duplicate names not atomic; delayed visibility can still yield preserved conflicting records, no silent winner.
-96e1481 initialized bootstrap marker and WASM discovery/confirm/mark methods.
-c0cdf46 normal Google flow, automatic private bootstrap open, IndexedDB NONSECRET clientID/connectedBefore preference, no token/key persistence, one no-prompt reopen attempt then explicit authorization fallback. Library/Connections/Activity only; ?developer=1 for old kit/S3/dev/Jobs/Recovery. Foreground due jobs auto advance with progress, bounded activity, optional diagnostics.
-5762ae9 real public OAuth config plus accurate Google setup blocker.
-6a9411f Core same-provider catalog checkpoint/restore separate from independent backup; timestamp field checkpoint_at_ms, independent recovery unchanged; new Drive bootstrap reserves recovery_id.
-0e898d4 PWA automatic checkpoint after catalog changes, periodic retry, restore only ABSENT initialized catalog; preserve corrupt present catalogs; missing both copies fail. Older bootstraps without recovery_id not auto-migrated.

## Validation

64 workspace tests passed (Core14,transport30,CLI20); native strictclippy passed; recent WASM strictclippy and release build passed. Six Playwright scenarios all pass real WASM with synthetic GIS/Drive and actual local dev-service regression; includes normal cross-device, recalled preferences, no private persistent state, exact recovery, automatic missing-index repair, corrupt-index preservation, both-copies-missing refusal; old kit expiry/cancel/reconnect/CAS tests retained developer mode. 3 public-asset integrity tests, JS tests, syntax and diffcheck pass. 98public assets~2.56MB. Latest /tmp/kplr-last-browser.log6passed. No live Google certification.

## Current uncommitted scope at writing

README.md, docs/DELIVERY.md, docs/TEST-RESULTS.md, web/google-drive-setup.html, this checkpoint. They align new flow and public setup blocker. Commit/push after inspecting status; generated dist current. Do not claim complete v1:32MiB cap, no external streaming, account-loss recovery, always-on execution, sharing service, old library migration, native Drive sessions.

## Next steps

1.Commit/push final current docs. Keep todo8/9 in progress or pending dependencies; live publishing/qualification still blocked.
2.Report successful actual project/client setup and locally tested normal flow succinctly. Ask approval/target for public Pages hosting/privacy URLs if next action is deployment; no invented public URL or paid domain.
3.Prioritize authenticated disposable provider qualification once Google app can authorize; static browser no-prompt refresh not guaranteed by mocks.
4.Continue functional gaps independently: large-file bounded-memory streaming, Core package consumer test, robust missing/corrupt catalog resolution, persistent operational notification routing. No visuals detour.
