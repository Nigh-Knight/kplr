# Current public deployment

- Stable PWA: https://kplr.pages.dev
- Privacy: https://kplr.pages.dev/privacy.html
- Use/limitations: https://kplr.pages.dev/terms.html
- Cloudflare Pages project: `kplr`, production branch `rebuild`.
- Current verified release source: `ebfe899`; deployment `d8e95426.kplr.pages.dev`.

User explicitly approved project creation, audited public static deployment, and using actual URLs for Google branding. No purchased domain, paid add-on, Functions backend, token database or private data deployed. Existing unrelated Cloudflare project untouched.

`dist/` uses the exact `scripts/public-assets.py` allowlist, secret-pattern scan and provenance tests.100public files including headers, ~2.57MB. No source tree copy, credential archive, Google client secret, local catalog or user content. Public OAuth client ID is intended public configuration.

Production browser checks: PWA/WASM loads; Google GIS loads; privacy/terms200; security headers; no console errors in fresh unauthenticated context after narrow CSP correction. Raw urllib request was403 from this environment, while actual browser navigation and same-origin fetch succeeded; do not represent that as universal network verification.

Google OAuth client allows `https://kplr.pages.dev` and `http://127.0.0.1:14173`. Google Audience verified **In production** after real Branding URLs saved. Full account authorization, consent wording and Drive readback/CAS remain unverified until user-approved live exercise. No appData/file mutations were made by the assistant during hosting setup.

## Update

```sh
nix develop --command bash scripts/build-web.sh
python3 scripts/test-public-assets.py
# Only for the already-approved kplr project:
wrangler pages deploy dist --project-name kplr --branch rebuild
```

Keep the stable origin: per-deployment URLs do not share IndexedDB or OAuth origins. Service-worker shell cache is content-versioned. Existing clients normally activate the update after old tabs close; updates do not intentionally delete IndexedDB. Don't reset browser storage as an update strategy.
