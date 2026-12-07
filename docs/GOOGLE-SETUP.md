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

## Public-launch blocker — Google currently retains Testing

The Audience page reports **Testing**, with **Publish app disabled** and a message requiring completed Branding configuration. The intended public release has NOT been achieved. No false homepage/privacy-policy URLs were entered and no test-user list was added against the user's public-audience preference.

Branding currently has no application homepage, public privacy-policy URL, terms URL, or authorized production domain. We need an actual approved hosting origin and accurate public privacy information. Public name/logo verification may also be required by Google; setting the app name alone is not verified branding. No domain purchase or Pages deployment has occurred. Once real URLs are available, finish Branding, inspect the exact remaining requirements, publish if permitted, and verify the consent screen.

## Live verification still pending

No Google app consent, appData creation, account-backed upload/readback/stale-CAS test or Pages-origin CORS test has run. Project/API/client configuration is not authenticated provider certification. Use disposable data only with explicit approval. The local origin must match exactly; localhost and alternate ports are not currently authorized.

Console: https://console.cloud.google.com/auth/overview?project=kplr-nigh-knight
