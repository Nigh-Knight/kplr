# Provider implementation and evidence boundary

## Selected path

One native/browser S3-compatible adapter, not many shallow integrations. Immutable opaque objects use scoped user credentials. R2 is the first **documented** catalog candidate because atomic conditional PUT semantics are explicit. An account must still pass approved conformance tests before relying on it.

No live account test has run. Local HTTP fixtures are NOT R2 conformance.

## Conditional catalog requirements

GET body + opaque quoted ETag; create with `If-None-Match: *`; update with `If-Match: <observed ETag>`. A conflict never falls back to unconditional PUT. Provider redirects, missing ETag, quota, expiry, network errors and incompatible configuration must fail visibly. Timeouts may commit remotely; reread before retry. Upload object IDs are random, so an interrupted upload can leave unreachable objects; no automated garbage collector deletes them.

Official public docs fetched during rebuild (2026-12-05 environment clock):

- [R2 conditional operations](https://developers.cloudflare.com/r2/api/s3/conditional-operations/): explicit atomic commit-time checks and 412 on stale preconditions.
- [AWS SigV4](https://docs.aws.amazon.com/AmazonS3/latest/developerguide/sig-v4-header-based-auth.html): HMAC signing, payload hash, canonical request and signed headers.
- [AWS PutObject](https://docs.aws.amazon.com/AmazonS3/latest/API/API_PutObject.html): conditional conflicts including 409/412.
- [B2 PutObject](https://www.backblaze.com/apidocs/s3-put-object): conditional PUT not established by the inspected page. Not qualified as authoritative concurrent catalog storage.
- [Filebase compatibility](https://filebase.com/docs/s3-api/compatibility-matrix): broad compatibility claims, no authenticated atomic-concurrency evidence here.

## CORS and credential setup — requires account owner

For a dedicated test bucket only, allow the exact PWA origin, methods GET/PUT/DELETE/HEAD, and request headers Authorization, Content-Type, If-Match, If-None-Match, x-amz-date, x-amz-content-sha256, x-amz-security-token when applicable. Expose ETag. Browser computes/signs Host but must not set the forbidden Host/Content-Length headers manually. Never put credentials in static build environment or deploy assets.

R2 uses `https://<account>.r2.cloudflarestorage.com` and region `auto`. Use a dedicated narrowly scoped bucket token. Browser keeps it in memory; explicitly exported connection/recovery kits are secrets. Costs, billing caps, retention, bucket CORS and actual Pages origin must be checked by the user. No configuration changes were performed.

## Temporary sharing

Core implements a `SharingProvider` boundary: verified reconstruction → temporary plaintext bytes → external upload API → receipt. Consent is mandatory; canonical objects/catalog remain byte-for-byte unchanged. A synthetic adapter test verifies this, not a live sharing service.

Public [storage.to API Markdown](https://storage.to/docs/api.md) was accessible (200), while `/docs/api` remained 403. It documents init → presigned PUT → confirm and an external file URL, owner tokens and expiry controls. Its `llms.txt` uses inconsistent response names (`url/is_multipart` versus `upload_url/type`). Actual CORS, upload semantics and recipient previews remain unverified. **No production sharing adapter is enabled** until those inconsistencies and account-free mutation approval are resolved. No Wormhole API or browser automation substitute is claimed.
