// Google-hosted authorization only; never client secrets, redirect tokens or web storage.
import { UserError } from './safety.js';
export const DRIVE_SCOPE = 'https://www.googleapis.com/auth/drive.file';
export const APPDATA_SCOPE = 'https://www.googleapis.com/auth/drive.appdata';
const SCOPES = ['openid', 'email', 'profile', DRIVE_SCOPE, APPDATA_SCOPE];
let loading;
const validToken = value => typeof value === 'string' && /^[A-Za-z0-9._~+/=-]{1,8192}$/.test(value);
export function validGoogleClientId(value) {
  return typeof value === 'string' && /^[a-zA-Z0-9_-]{8,180}\.apps\.googleusercontent\.com$/.test(value);
}
export function loadGoogleIdentity() {
  if (globalThis.google?.accounts?.oauth2) return Promise.resolve();
  if (loading) return loading;
  loading = new Promise((resolve, reject) => {
    const script = document.createElement('script');
    script.src = 'https://accounts.google.com/gsi/client';
    script.async = true;
    const timer = setTimeout(() => { script.remove(); loading = null; reject(new UserError('Google sign-in did not load. Check connectivity and retry.')); }, 20000);
    script.onload = () => {
      clearTimeout(timer);
      if (globalThis.google?.accounts?.oauth2) resolve();
      else { loading = null; reject(new UserError('Google sign-in is unavailable. Reload before retrying.')); }
    };
    script.onerror = () => { clearTimeout(timer); loading = null; script.remove(); reject(new UserError('Google sign-in could not load. Check connectivity or content blocking.')); };
    document.head.append(script);
  });
  return loading;
}
// Called synchronously from a click after the library is loaded: no await before popup.
export function authorizeGoogle(clientId, { automatic = false } = {}) {
  if (!validGoogleClientId(clientId)) return Promise.reject(new UserError('Enter your registered Google web OAuth client ID, not a client secret.'));
  if (!globalThis.google?.accounts?.oauth2) return Promise.reject(new UserError('Load Google sign-in first, then press Authorize.'));
  return new Promise((resolve, reject) => {
    let finished = false;
    const finish = (error, result) => {
      if (finished) return;
      finished = true; clearTimeout(timer);
      if (error) reject(error); else resolve(result);
    };
    const timer = setTimeout(() => finish(new UserError('Google authorization timed out. Try again; no library was changed.')), 120000);
    try {
    const client = google.accounts.oauth2.initTokenClient({
      client_id: clientId, scope: SCOPES.join(' '), include_granted_scopes: false,
      callback: response => {
        const expires = Number(response.expires_in);
        if (response.error || !validToken(response.access_token) || !Number.isFinite(expires) || expires <= 60 || !google.accounts.oauth2.hasGrantedAllScopes(response, ...SCOPES)) {
          finish(new UserError('Google did not grant the required file access. Authorize the requested scope to continue.')); return;
        }
        finish(null, { token: response.access_token, expiresAt: Date.now() + Math.min(expires, 86400) * 1000 - 30000, clientId });
      },
      error_callback: () => finish(new UserError('Google authorization was cancelled or its popup was blocked. Allow the popup and try again.')),
    });
    client.requestAccessToken({ prompt: automatic ? 'none' : 'select_account' });
    } catch { finish(new UserError('Google authorization could not start. Check the client registration and reload.')); }
  });
}
