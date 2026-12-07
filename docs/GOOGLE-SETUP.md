# Google Cloud setup record

User-approved project: `kplr-nigh-knight`, display name **kplr**, no organization. Project number `1071133123118`. Support/developer contact: `name.of.kepler@gmail.com`. Intended audience: External / public (not a maintained test-user list). Public branding approval remains Google's decision.

## Verified account changes

- Project created and verified ACTIVE.
- `drive.googleapis.com` enabled and listed as Google Drive API.
- Billing checked: `billingEnabled: false`, no billing account attached.
- Commands used temporary Nix `google-cloud-sdk` and isolated ignored `.dev/gcloud` configuration. No profile installs, old provider credentials, or personal library access.

## Still blocked / not claimed complete

Google Auth Platform branding, audience publishing, OAuth Web client and public client ID have NOT been created. The available automation browser redirects to Google login; CLI authorization does not create a Console browser session. IAM OAuth clients and IAP clients are not consumer Google sign-in clients. No undocumented Console APIs used and no unrelated MCP service enabled.

Open https://console.cloud.google.com/auth/overview?project=kplr-nigh-knight in the automation browser and sign in, or configure the following in your own browser and provide only the public client ID:

- App name `kplr`, support/developer contact above.
- External audience, public release target. Follow Google's publishing/branding verification requirements; do not claim verified branding merely from a saved display name.
- Web application OAuth client `kplr web`.
- Authorized JavaScript origin `http://127.0.0.1:14173` (confirmed). Add `http://localhost:14173` only if actually used. No production origin has been selected/deployed.
- Scopes: `openid`, `email`, `profile`, `https://www.googleapis.com/auth/drive.file`, `https://www.googleapis.com/auth/drive.appdata`.
- Browser popup flow: no backend callback URI or client secret in PWA.

No actual Google consent/upload/readback/CAS test or Pages deployment has run. Enabling an API is not application/provider verification.
