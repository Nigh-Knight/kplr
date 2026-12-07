import { UserError } from './safety.js';
import { validGoogleClientId } from './google-auth.js';
const id = value => typeof value === 'string' && /^[a-zA-Z0-9_-]{8,128}$/.test(value);
export function validateDriveKit(input) {
  if (!input || input.kind !== 'google-drive' || input.format !== 1 || !/^[a-f0-9]{64}$/i.test(input.key ?? '') || !validGoogleClientId(input.client_id)) {
    throw new UserError('This is not a valid kplr Google Drive recovery kit.');
  }
  const d = input.drive;
  if (!d || !id(d.folder_id) || !id(d.catalog_id) || d.folder_id === d.catalog_id || (d.recovery_id != null && (!id(d.recovery_id) || [d.folder_id, d.catalog_id].includes(d.recovery_id)))) {
    throw new UserError('The Drive library needs distinct valid folder, catalog and optional checkpoint IDs.');
  }
  // Whitelist only durable identity. Supplied access/refresh tokens are discarded.
  return { format: 1, kind: 'google-drive', key: input.key.toLowerCase(), client_id: input.client_id,
    drive: { folder_id: d.folder_id, catalog_id: d.catalog_id, recovery_id: d.recovery_id || null } };
}
export function driveViewConfig(kit) {
  return { ...kit, primary: 'google-drive', recovery: null, providers: [{ id: 'google-drive', label: 'Google Drive', kind: 'drive', failure_domain: 'google-drive-account', endpoint: 'https://www.googleapis.com' }] };
}
export function exportConnection(config) {
  return config.kind === 'google-drive' ? validateDriveKit(config) : config;
}
export function assertDriveAuthorization(auth, clientId) {
  if (!auth || auth.clientId !== clientId || auth.expiresAt <= Date.now()) throw new UserError('Google authorization expired or belongs to a different client. Reauthorize Google, then reopen your recovery kit.');
}
