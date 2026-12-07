# Current public deployment

- Stable PWA: https://kplr.pages.dev
- Privacy: https://kplr.pages.dev/privacy.html
- Use/limitations: https://kplr.pages.dev/terms.html
- Cloudflare Pages project: `kplr`, production branch `rebuild`.
- Current verified release source: `f183805`; deployment `a2d93867.kplr.pages.dev`.

User explicitly approved project creation, audited public static deployment, and using actual URLs for Google branding. No purchased domain, paid add-on, Functions backend, token database or private data deployed. Existing unrelated Cloudflare project untouched.

`dist/` uses the exact `scripts/public-assets.py` allowlist, secret-pattern scan and provenance tests.100public files including headers, ~2.57MB. No source tree copy, credential archive, Google client secret, local catalog or user content. Public OAuth client ID is intended public configuration.

Production browser checks: PWA/WASM loads; Google GIS loads; privacy/terms200; security headers; no console errors in fresh unauthenticated context after narrow CSP correction. Raw urllib request was403 from this environment, while actual browser navigation and same-origin fetch succeeded; do not represent that as universal network verification.

## Reproduced production reload failure and fix

User reported “site can't be reached”. Reproduced Chrome `ERR_FAILED` with a service-worker-controlled reload. DNS and HTTP200 were healthy. Cloudflare redirects `/index.html` to `/`; Cache.addAll stored a followed-redirect response under the index key. Chrome rejects returning that response for a navigation with manual redirect mode. Fix `ce70f00` rewraps cached redirected responses, preserving body/headers without redirect provenance. Local preview now mirrors Pages' index308 redirect and a browser regression covers multiple online and offline controlled reloads. Seven browser scenarios pass. Real production recheck: two controlled reloads200 and offline shell pass.

Existing broken clients can open `https://kplr.pages.dev/?update=ce70f00` once (query navigations bypass old shell cache), close all app tabs and reopen the stable URL to activate the new worker. Do not clear IndexedDB or secret state as a workaround.

Google OAuth client allows `https://kplr.pages.dev` and `http://127.0.0.1:14173`. Google Audience verified **In production** after real Branding URLs saved. Full account authorization, consent wording and Drive readback/CAS remain unverified until user-approved live exercise. No appData/file mutations were made by the assistant during hosting setup.

## Update

```sh
nix develop --command bash scripts/build-web.sh
python3 scripts/test-public-assets.py
# Only for the already-approved kplr project:
wrangler pages deploy dist --project-name kplr --branch rebuild
```

## Release notifications

`f183805` adds waiting-worker detection, periodic visible/online update checks and a bell notification with explicit Reload to update. No automatic transfer interruption. The current tab refuses activation during active work or unsaved key setup. A real HTTP worker-version change regression verifies activation/reload and preserved IndexedDB preference;8browser scenarios pass. Closed app is not a push channel: notice appears when running/opened. Clients from before this feature need one normal close/reopen/update to acquire it. This implementation does not coordinate active transfers in other open tabs; users should finish operations in all tabs before applying.

Keep the stable origin: per-deployment URLs do not share IndexedDB or OAuth origins. Service-worker shell cache is content-versioned. Existing clients normally activate the update after old tabs close; updates do not intentionally delete IndexedDB. Don't reset browser storage as an update strategy.
