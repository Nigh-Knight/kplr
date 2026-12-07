// Remember only non-secret connection preferences. Drive remains authoritative;
// OAuth tokens and library keys are never needed in this device preference store.
const DB = 'kplr-device';
function database() {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DB, 1);
    request.onupgradeneeded = () => { if (!request.result.objectStoreNames.contains('preferences')) request.result.createObjectStore('preferences'); };
    request.onerror = () => reject(new Error('Device storage unavailable'));
    request.onsuccess = () => resolve(request.result);
  });
}
export async function rememberedGoogle() {
  const db = await database();
  try { return await new Promise((resolve, reject) => {
    const request = db.transaction('preferences').objectStore('preferences').get('google');
    request.onsuccess = () => resolve(request.result || null);
    request.onerror = () => reject(new Error('Device storage unavailable'));
  }); } finally { db.close(); }
}
export async function rememberGoogle(clientId) {
  const db = await database();
  try { await new Promise((resolve, reject) => {
    const transaction = db.transaction('preferences', 'readwrite');
    transaction.objectStore('preferences').put({ clientId, connectedBefore: true }, 'google');
    transaction.oncomplete = resolve;
    transaction.onerror = () => reject(new Error('Device storage unavailable'));
    transaction.onabort = transaction.onerror;
  }); } finally { db.close(); }
}
export async function forgetGoogle() {
  const db = await database();
  try { await new Promise((resolve, reject) => {
    const transaction = db.transaction('preferences', 'readwrite');
    transaction.objectStore('preferences').delete('google');
    transaction.oncomplete = resolve;
    transaction.onerror = () => reject(new Error('Device storage unavailable'));
  }); } finally { db.close(); }
}
