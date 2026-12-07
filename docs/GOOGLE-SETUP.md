# Google Cloud setup record

User-approved project: `kplr-nigh-knight`, display name **kplr**, no organization. Project number `1071133123118`. Support/developer contact: `name.of.kepler@gmail.com`. Intended audience: External / public, not a maintained test-user list.

## Verified account changes

- Project created and verified ACTIVE; `drive.googleapis.com` enabled.
- Billing checked: `billingEnabled: false`, no billing account attached.
- Google Auth Platform created through the signed-in Console: app name **kplr**, support/developer email above, External audience.
- User explicitly authorized acceptance of Google's API Services User Data Policy before its checkbox was accepted.
- Web OAuth client **kplr web** created with the authorized JavaScript origin **http://127.0.0.1:14173**. No redirect URI, AI-agent client mode, or production origin was added.
- Public client ID: `1071133123118-4bseotj7funoqvuksdoiiuum3kfridr0.apps.googleusercontent.com`; configured in `web/public-config.json`. Client IDs are public configuration. No client secret was copied to Git, the PWA, or diagnostic output.
- Saved scopes: `openid`, `https://www.googleapis.com/auth/userinfo.email`, `https://www.googleapis.com/auth/userinfo.profile`, `https://www.googleapis.com/auth/drive.file`, `https://www.googleapis.com/auth/drive.appdata`. Console groups these under non-sensitive scopes. No broad Drive permission requested.
- CLI used temporary Nix `google-cloud-sdk` and isolated ignored `.dev/gcloud` configuration; Console browser login was performed by the user. No profile installs, old provider credentials or personal library access.

## Public hosting and OAuth publishing

User explicitly approved creation/deployment of a Cloudflare Pages project using its supplied address. Created new Pages project `kplr`, production branch `rebuild`; unrelated existing project unchanged. Production URL **https://kplr.pages.dev**. Current deployment `https://d8e95426.kplr.pages.dev` serves audited static assets only. No domain purchase or paid add-on.

Branding saved with homepage `https://kplr.pages.dev`, privacy `https://kplr.pages.dev/privacy.html`, terms `https://kplr.pages.dev/terms.html`, authorized domain `kplr.pages.dev`. Web OAuth client additionally allows origin `https://kplr.pages.dev`; original local origin retained.

Google Audience now reports **In production**, after the user-approved public-release confirmation. No test-user list required by this publishing mode. This is publishing status, not a claim of separate logo/brand verification or provider certification. No logo uploaded. Actual consent wording still needs user verification.

Browser production checks confirm app/WASM/GIS load, policy pages200 and security headers. An observed GIS inline style CSP violation was fixed with the exact stylesheet hash (not unsafe-inline); a fresh browser context now reports no console errors. Synthetic browser suite6passed. If Google changes that CSS, inspect and update the narrow hash rather than weakening CSP.

## Live verification still pending

No Google app consent, appData creation, account-backed upload/readback/stale-CAS test or Pages-origin CORS test has run. Project/API/client configuration is not authenticated provider certification. Use disposable data only with explicit approval. The local origin must match exactly; localhost and alternate ports are not currently authorized.

Console: https://console.cloud.google.com/auth/overview?project=kplr-nigh-knight
