# Provider leads and evidence

## Status and limits of this research

Public checks were performed on 2026-12-04 (environment clock). No accounts were created; no credentials were used; no test data uploaded; no browser-origin conformance suite run. Facts below are official-page statements retrieved at that time, not guarantees or account entitlements.

The user wants discovery beyond the familiar services, not repeated baseline comparisons. A Perplexity report was supplied, but it mostly re-evaluated known providers. It is not valid JSON (citations outside strings, Markdown in URL fields) and contains overconfident summary labels. Do not ingest it as executable configuration or treat all its claims as checked.

All current plans must be rechecked before release. GB/GiB and monthly storage/bandwidth accounting can differ. Do not add all headline quotas and call the result usable resilient capacity.

## Storage candidates

| Provider | Public evidence / approximate allowance | Role and unresolved issues |
|---|---|---|
| Google Drive | Known baseline: ~15 GB shared with Gmail/Photos; not re-audited comprehensively in final public-check pass | Existing integration. Verify scopes, distribution approval, actual quota, inactivity, resumable/range/CORS from Pages |
| Dropbox | Known ~2 GB base; fetched inactivity support says 12 months, counting login or additions/edits/deletions | Small objects/catalog candidate. Report's claimed future six-month change was not verified; do not adopt silently |
| OneDrive | Known ~5 GB shared Microsoft storage; full policy audit pending | Verify Graph write/list/range/session and browser redirect behavior. Report says use temporary downloadUrl; independently confirm |
| MEGA | Known ~20 GB; support page says inactivity deletion process takes at least ten months and login/use stops it | Native crypto and SDK/API publication conditions need audit. Legacy uses MEGAcmd, not browser-compatible by assumption |
| Blomp | Official homepage retrieved: **40 GB base**, referrals up to 400 GB, S3 and Swift advertised | Valuable correction from old 20 GB claim. Verify free account's real quota, S3/Swift contract, scope, CORS and retention. Free login requirement unresolved |
| Koofr | Known ~10 GB; official inactivity page says warnings after two years without login | WebDAV/API candidate. Whether API/WebDAV use satisfies login rule unknown |
| Filen | ~10 GB/GiB wording varies; official API welcomes third-party clients; official terms require free login every three months with warning/deletion process | Candidate with activity risk; API login semantics, Rust/browser SDK, byte recovery and free restrictions need tests |
| Cloudflare R2 | Official pricing: **10 GB-month Standard**, 1M Class A and 10M Class B requests monthly, free Internet egress | Strong object candidate, not a hard free-only cap. Signing, scoped user credentials, bucket CORS, billing and recovery required |
| Backblaze B2 | Official pricing: **first 10 GB free**, free egress up to 3× average monthly storage; ordinary excess $0.01/GB. Page advertised $6.95/TB/30 days | Strong object candidate. Versions consume capacity; scoped keys, exact fees/caps and Native/S3 browser differences need tests |
| Filebase | Official free page: **5 GB pooled Object Storage/IPFS**, free object egress, 10 GB IPFS bandwidth, no card. Official bucket CORS docs cover browser clients and GET/PUT/POST/DELETE/HEAD | Main genuinely new free-capacity lead. Confirm real plan, retention, scopes, bytes, bandwidth inconsistencies. IPFS CID is not a raw file hash; public copies may survive unpinning |
| Supabase Storage | Official pricing: **1 GB**, **50 MB/file**, free projects pause after one week inactive; 5 GB egress and 5 GB cached egress separately | Possible small-object/log/catalog-copy service; not sole critical state due to availability. No DB/schema implementation chosen. Avoid service-role credentials in browser |
| Bunny Storage | Official docs: **$1 monthly minimum**, free Storage API egress and no API fees; CDN delivery separate | Optional paid adapter, not permanent free capacity. Retention, credential scope, protocols and CORS need tests |
| Storj | Official pricing: **30-day trial**, $5 minimum for stated paid plans | Optional paid object provider, not historical permanent 150 GB free tier. Verify post-trial retention and billing; report's corporate continuity claims not established in our checks |
| Nextcloud | Software, no free hosted capacity inherently supplied | Future compatibility for users with existing instances. Host-specific retention/quotas/CORS; not a new storage allocation |

## Unusual / noncritical hosts

| Provider | Publicly checked | Remaining restrictions |
|---|---|---|
| Catbox | FAQ states account uploads permanent, anonymous uploads expire after two years without hits. Tools page documents fileupload, account deletefiles and albums. FAQ states 1:1 original-byte preservation | Unlisted public/bearer URLs are not authenticated private objects. Listed prohibited types/content and commercial-hotlink rules apply. 200 MB/file is a previous reported value, not re-established in final checks. Verify encrypted blobs, quotas, API CORS and access from user's region |
| Pixeldrain | FAQ: 60-day inactivity expiry; reset requires >10% of file in one request, at most once/24h. Explicitly says free service is not for backups/long-term storage | Stage/share role, not dependable archival capacity. Free daily download figures have varied across docs. Paid filesystem is a separate product. No reliance on fake retention traffic |
| CDNZero | Pricing: **3 GB storage**, **15 GB/month transfer**, **50k requests/month**, free public-only. Docs now explicitly say **2 GB/file**, list images, videos, Office/PDF/text, fonts, web assets and ZIP | Final fetched docs are dashboard-oriented; no verified asset management API contract or retention. Docs changing versus earlier report; do not assume an API from website upload. Experimental |
| Cloudinary | **25 shared credits**, not independent 25 GB storage + bandwidth allowances. Official browser-upload docs; client deletion token limited to ten minutes | Not prioritized bulk storage. Resource/format restrictions, original-byte retrieval, signed admin management, raw encrypted objects and shared-credit economics need audit |
| Gofile | Public API URL returned 200 but only JS shell in final direct requests | Report claims free uploads/mutations but Premium listing/direct links and server-side token rules; these detailed claims were NOT independently established. Temporary service until proven otherwise |

Public readability does not alone make encrypted data unsuitable: assess allowed encrypted objects, durability, availability, integrity and metadata exposure separately. Do not categorically reject all public hosts as incapable of holding encrypted copies, but do not grant them archival status without evidence.

## Temporary sharing candidates — none fully cleared

- **storage.to:** report describes init → presigned R2 upload → confirm, up to 25 GB/file, default 3 days / configurable 1–7 days, passwords, owner tokens, early deletion and existing recipient page. Final direct documentation requests returned **403**; search-index evidence is weaker. CORS, exact quotas and image/PDF/audio/video previews remain unverified. Report says backed by R2: check shared failure domain before counting independence. Strong lead, not approved dependency.
- **tmpfile.link:** reported ~100 MB anonymous files retained seven days. Final requests reset/failed. API currentness, retention, deletion and recipient viewer unknown.
- **Wormhole.app:** native E2EE browser product, not Magic Wormhole/blockchain. Report says 5 GB server-stored for 24h, up to 10 GB with sender online for larger transfers. Final FAQ returned 502; no supported external upload API established. No integration commitment.
- **Fliko:** useful viewer reference, no established public developer API; do not build around web automation.
- **0x0.st:** user mentioned a failure/outage. Not checked here and not a selected provider.
- Gokapi/LokalTransfer/Uguu software requiring hosting are not a way to gain free hosted capacity and do not satisfy the user's no-custom-sharing-server direction by themselves.

An existing download landing page does not prove an inline gallery/player exists. Test the actual recipient experience for each required file type. No custom recipient viewer is authorized to fill the gap.

## Source links

- https://filebase.com/free/
- https://filebase.com/docs/s3-api/cors
- https://www.blomp.com/
- https://www.blomp.com/terms-and-conditions/
- https://filen.io/terms
- https://docs.filen.io/docs/api/
- https://catbox.moe/faq.php
- https://catbox.moe/tools.php
- https://docs.pixeldrain.com/questions_and_answers/
- https://www.cdnzero.com/pricing
- https://www.cdnzero.com/docs
- https://cloudinary.com/pricing
- https://cloudinary.com/documentation/client_side_uploading
- https://www.storj.io/pricing/
- https://bunny.net/docs/storage/pricing
- https://supabase.com/pricing
- https://developers.cloudflare.com/r2/pricing/
- https://www.backblaze.com/cloud-storage/pricing
- https://koofr.eu/help/privacy-and-safety-on-koofr/what-happens-if-my-account-is-inactive/
- https://help.mega.io/accounts/create-account/account-expiry
- https://help.dropbox.com/account-access/email-about-inactive-account
- https://storage.to/docs/api
- https://tmpfile.link/blog/api-temporary-upload-guide
- https://gofile.io/api
- https://wormhole.app/faq

## What still needs doing

Run the account-backed and actual-origin conformance checks in ENGINEERING.md after user approval. Do not claim public research gives storage guarantees. Provider selection remains open and extensible; this list is not an all-at-once implementation mandate.
