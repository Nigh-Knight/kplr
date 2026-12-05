export const MAX_FILE_BYTES = 32 * 1024 * 1024;

export class UserError extends Error {}

export function safeFilename(value, fallback = 'recovered-file') {
  const clean = String(value ?? '').normalize('NFC')
    .replace(/[\\/<>:"|?*\u0000-\u001f\u007f\u202a-\u202e\u2066-\u2069]/g, '_')
    .replace(/^\.+/, '').replace(/[. ]+$/, '').trim();
  const name = Array.from(clean).slice(0, 180).join('') || fallback;
  return /^(con|prn|aux|nul|com[0-9]|lpt[0-9])(?:\.|$)/i.test(name) ? `_${name}` : name;
}

export function validateConfig(input) {
  if (!input || typeof input !== 'object' || !/^[a-f0-9]{64}$/i.test(input.key ?? '')) {
    throw new UserError('Use the original 64-character hexadecimal vault key.');
  }
  if (!Array.isArray(input.providers) || input.providers.length < 1 || input.providers.length > 16) {
    throw new UserError('Configure between one and sixteen storage providers.');
  }
  const ids = new Set();
  const providers = input.providers.map((p) => {
    if (!p || typeof p !== 'object' || typeof p.id !== 'string' || !/^[a-zA-Z0-9_-]{1,64}$/.test(p.id) || ids.has(p.id)) {
      throw new UserError('Each provider needs a unique ID containing only letters, numbers, underscores or hyphens.');
    }
    ids.add(p.id);
    if (!['dev', 's3'].includes(p.kind) || typeof p.label !== 'string' || !p.label.trim() || p.label.length > 120 || typeof p.failure_domain !== 'string' || !p.failure_domain.trim()) {
      throw new UserError('Each provider needs a label, failure domain and supported connection type.');
    }
    let url;
    try { url = new URL(p.endpoint); } catch { throw new UserError('Enter a complete provider endpoint URL.'); }
    const local = ['localhost', '127.0.0.1', '[::1]'].includes(url.hostname);
    if (url.username || url.password || url.search || url.hash || (url.protocol !== 'https:' && !(p.kind === 'dev' && local && url.protocol === 'http:'))) {
      throw new UserError('Provider endpoints need HTTPS, with no embedded credentials, query or fragment. Only loopback development endpoints may use HTTP.');
    }
    if (p.kind === 's3' && (!p.bucket || !p.region || !p.access_key || !p.secret_key)) {
      throw new UserError('S3 connections need a bucket, region, access key and secret key.');
    }
    const result = { id: p.id, label: p.label.trim(), failure_domain: p.failure_domain.trim(), kind: p.kind, endpoint: url.href.replace(/\/+$/, '') };
    for (const key of ['bucket', 'region', 'access_key', 'secret_key', 'session_token']) {
      if (p[key] != null && typeof p[key] !== 'string') throw new UserError('Provider connection fields must be text.');
      result[key] = p[key] || null;
    }
    return result;
  });
  if (!ids.has(input.primary) || (input.recovery != null && input.recovery !== '' && !ids.has(input.recovery))) {
    throw new UserError('Choose configured providers for the primary catalog and recovery copy.');
  }
  if (input.primary === input.recovery) throw new UserError('Put the recovery copy on a different provider from the primary catalog.');
  return { key: input.key.toLowerCase(), primary: input.primary, recovery: input.recovery || null, providers };
}

export function devConfig(base, key) {
  const url = new URL(base);
  if (!['localhost', '127.0.0.1', '[::1]'].includes(url.hostname)) {
    throw new UserError('The development service must use a loopback address. Use S3-compatible storage for remote connections.');
  }
  if (url.search || url.hash || url.username || url.password || !['http:', 'https:'].includes(url.protocol)) {
    throw new UserError('Use a clean HTTP or HTTPS loopback development address.');
  }
  const root = url.href.replace(/\/+$/, '');
  return validateConfig({ key, primary: 'local-a', recovery: 'local-b', providers: ['local-a', 'local-b', 'local-c', 'spare'].map((id) => ({ id, label: id === 'spare' ? 'Local spare' : `Local ${id.slice(-1).toUpperCase()}`, failure_domain: `simulated-${id}`, kind: 'dev', endpoint: `${root}/stores/${id}` })) });
}

export function errorText(error) {
  if (error instanceof UserError) return error.message;
  const messages = {
    NotFound: 'The catalog or an object was not found. Check the connection, or restore a missing catalog from Recovery.',
    Conflict: 'The library changed elsewhere. Refresh before trying again; your original files are unchanged.',
    Unauthorized: 'A provider rejected access. Check credentials and permissions, then reconnect.',
    Quota: 'A provider is out of storage. Free capacity or choose another destination, then retry.',
    RateLimited: 'A provider is limiting requests. Wait before retrying.',
    Unavailable: 'A provider could not be reached. Check your connection, endpoint and browser CORS settings, then retry.',
    Integrity: 'Integrity verification failed. Keep the original and check the vault key and providers.',
    Invalid: 'The operation is not valid for this configuration. Check the key, file size, policy and independent provider placement.'
  };
  return messages[error?.name] || 'The operation could not complete. Check connectivity and your configuration, then try again. No original file was removed.';
}

export function providerIds(file) {
  return Array.isArray(file.provider_ids) ? [...new Set(file.provider_ids.filter((id) => typeof id === 'string'))] : [];
}

// File-type artwork is metadata-only. It never selects privacy or importance.
export function fileIcon(name) {
  const extension = String(name).split('.').pop().toLowerCase();
  if (['jpg', 'jpeg', 'png', 'gif', 'webp', 'heic', 'avif', 'svg'].includes(extension)) return 'image';
  if (['mp4', 'mkv', 'mov', 'avi', 'webm'].includes(extension)) return 'video';
  if (['mp3', 'flac', 'wav', 'ogg', 'm4a'].includes(extension)) return 'audio';
  if (['zip', 'tar', 'gz', '7z', 'rar'].includes(extension)) return 'archive';
  return 'file';
}

export function healthLabel(file, now = Date.now()) {
  if (file.health === 'unrecoverable') return 'Unrecoverable at last check';
  if (file.health === 'degraded') return 'Degraded at last check';
  if (file.health === 'verified' && file.verified_at_ms) {
    return now - file.verified_at_ms > 86400000 ? 'Verification is over a day old' : 'Verified at last check';
  }
  return 'Not yet verified';
}
