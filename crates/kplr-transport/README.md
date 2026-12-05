# kplr-transport

`ConnectionConfig`, `ProviderConfig`, `ConnectionConfig::engine()` and `dev_config()` implement `docs/INTERFACES.md` unchanged. `HttpStore::new(&ProviderConfig)` also exposes the `kplr_core::ObjectStore` implementation for focused tests/integration. Config, stores and credentials deliberately do **not** implement `Debug`. Serialization is for explicit user-controlled config/recovery-kit export, not logging or browser storage.

## Protocol and trust boundaries

- Dev: `GET/PUT/DELETE {endpoint}/objects/kplr-v1/{key}`. Only loopback HTTP/HTTPS, no credentials/auth semantics. `localhost` is pinned to `127.0.0.1`; use `[::1]` explicitly for IPv6. `dev_config` uses `local-a`, `local-b`, `local-c`, `spare`; its `simulated-*` failure domains are four folders on one server, **not independent durability**.
- S3: HTTPS, path-style `{endpoint}/{bucket}/kplr-v1/{key}`, SigV4 service `s3`. Supports access/secret keys and optional session tokens. SHA-256, HMAC-SHA256 and UTC date formatting are portable Rust; Core supplies the native/JS wall clock. System clock accuracy matters. No listing/presigning/multipart or automatic credential refresh.
- Endpoints reject userinfo, query, fragment, escapes, backslashes, whitespace/control characters and dot segments **before** URL normalization. Catalog-provided keys must be nonempty ASCII path segments containing only letters/digits/`-_.`, with no empty/dot/traversal segments. Inputs are never joined as absolute URLs. This intentionally supports opaque Core keys, not arbitrary user filenames.
- `If-None-Match: *` and exact strong `If-Match` are transmitted and included in S3 signatures. GET/PUT require one valid strong quoted ETag; no hash is substituted for a missing validator. Missing browser-exposed ETag is a hard error.
- Native reqwest refuses redirects, disables automatic retries/proxies/referrers, uses rustls certificate validation, and has 10-second connect / 30-second read / 60-second request timeouts. No proxy support is presently offered.
- Upstream reqwest 0.12 WASM has no Fetch redirect-policy control. Browser code therefore builds the same reqwest request, then executes a small `web-sys` Fetch adapter with `redirect: error`, `credentials: omit`, `cache: no-store`, empty referrer, and an abort-on-drop guard. It does **not** rely on detecting the final URL after credentials have already been forwarded. Browser Host and Content-Length are never manually set.
- Both executors stream responses with a **40 MiB** object ceiling and **16 KiB** error-body ceiling, checking Content-Length when available and accumulated bytes regardless. The browser checks JS chunk length before allocating the Rust copy. Browser transport aborts requests after 60 seconds while the JavaScript event loop is running; a suspended browser can delay its timer. Closing the app is not durable background execution.

## Catalog backend qualification

`ConnectionConfig::engine()` allows primary/recovery catalogs only on dev or Cloudflare R2. R2 uses region **`auto`**, the official `<32-hex-account-id>[.eu|.fedramp].r2.cloudflarestorage.com` hostname, HTTPS port 443 and no endpoint path. Other S3 endpoints can be blob providers, not primary/recovery. There is no capability override or claim that unknown providers implement atomic conditional PUT.

Exact rejection reason:

> catalog primary/recovery requires dev or Cloudflare R2: atomic conditional PUT is not qualified for this S3 endpoint

This is based on [R2's documented atomic conditional operations](https://developers.cloudflare.com/r2/api/s3/conditional-operations/), not an authenticated live-provider test. Direct low-level `HttpStore` construction is for object operations and does not designate or qualify a catalog backend. S3-compatible providers still require real credentials, TLS and deployment-specific CORS qualification before production use.

## Safe failures and retry guidance

No response body, URL, object key, credential or raw reqwest/JS error is returned or logged. Standard mapping:

| Response | Core error |
| --- | --- |
| 404 | `NotFound` |
| 409 / 412 | `Conflict` |
| 401 / 403 | `Unauthorized` |
| 429 | `RateLimited` |
| 507 | `Quota` |
| network / timeout / 408 / 425 / 5xx | `Unavailable` |
| redirects / malformed success / unknown 4xx | fixed redacted `Invalid` |

Bounded S3 error XML recognizes only known `<Code>` values: expired/invalid token, request expiry/clock skew map to `Unauthorized`; throttling maps to `RateLimited`; known quota codes map to `Quota`. The fixed Core error enum has no separate expiry variant: `Unauthorized` means reconnect/refresh credentials and, for clock-skew cases, correct the device clock. No provider message is echoed. Credentials have no expiry field in the agreed config, so expiry cannot be predicted locally.

`retry_class(&Error)` returns `Never`, `RefreshCredentials`, `ReloadAndResolveConflict`, or `BackoffAndReconcileWrites`. These are advice, **not automatic retries**. Writes that lose their response may already have committed; reload/reconcile state before any retry. Conflicts must never be replayed silently. Auth failures do not trigger loops or implicit credential refresh. On read failures clients can back off; quota and integrity failures require intervention.

## Browser requirements

Provider CORS must allow the actual app origin, methods GET/PUT/DELETE, and request headers Authorization, Content-Type, If-Match, If-None-Match, X-Amz-Date, X-Amz-Content-Sha256, X-Amz-Security-Token (when used). Expose **ETag**. A provider may need explicit allowed headers rather than a wildcard. Browser CORS/network/redirect failures are intentionally indistinguishable `Unavailable` errors. HTTPS-hosted app access to HTTP loopback may be constrained by browser mixed-content/private-network rules; use the local development origin for dev testing. Do not cache provider objects in a service worker.

## Verification

Synthetic local tests cover the [official AWS GET signing vector](https://docs.aws.amazon.com/AmazonS3/latest/API/sig-v4-header-based-auth.html), an independently calculated Python-stdlib HMAC path-style PUT signature (port, repeated/sorted query parameters, literal `+`, token and If-Match), query/path canonicalization, clock formatting, endpoint/key injection rejection, config/catalog qualification, redacted status/credential-expiry mapping, strong ETag validation, real HTTP conditional headers and byte round-trip, redirect refusal, conflicts without replay, timeout/error-body/response truncation handling, and object limits with and without Content-Length.

Commands after workspace integration:

```sh
cargo test -p kplr-transport
cargo fmt -p kplr-transport --check
cargo clippy -p kplr-transport --all-targets -- -D warnings
cargo check -p kplr-transport --target wasm32-unknown-unknown
cargo clippy -p kplr-transport --target wasm32-unknown-unknown -- -D warnings
```

Native tests and WASM compilation do not prove authenticated S3 interoperability or actual deployed-origin CORS/browser behavior. No account or remote object mutations are performed by this test suite.
