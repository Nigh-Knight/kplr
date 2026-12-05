import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { safeFilename, validateConfig, devConfig, errorText, providerIds, healthLabel, fileIcon, UserError } from './safety.js';

assert.equal(fileIcon('synthetic.JPG'), 'image');
assert.equal(fileIcon('synthetic.mp4'), 'video');
assert.equal(fileIcon('synthetic.zip'), 'archive');
assert.equal(fileIcon('unknown'), 'file');
const key = 'ab'.repeat(32);
const config = devConfig('http://127.0.0.1:8787', key);
assert.equal(config.providers.length, 4);
assert.equal(config.providers[3].id, 'spare');
assert.equal(config.providers[0].endpoint, 'http://127.0.0.1:8787/stores/local-a');
assert.equal(validateConfig(config).key, key);
assert.throws(() => devConfig('http://example.com', key), UserError);
assert.throws(() => devConfig('http://127.0.0.1:8787?secret=bad', key), UserError);
assert.throws(() => validateConfig({ ...config, key: 'bad' }), UserError);
assert.throws(() => validateConfig({ ...config, recovery: config.primary }), UserError);
assert.throws(() => validateConfig({ ...config, providers: [config.providers[0], config.providers[0]] }), UserError);
for (const endpoint of ['http://example.com', 'https://user:secret@example.com', 'https://example.com?token=bad', 'https://example.com/#secret']) {
  assert.throws(() => validateConfig({ ...config, providers: config.providers.map((p) => ({ ...p, endpoint })) }), UserError);
}
assert.equal(safeFilename('../../secret.html'), '_.._secret.html');
assert.equal(safeFilename('NUL.txt'), '_NUL.txt');
assert.equal(safeFilename('\u202efile.html'), '_file.html');
assert.equal(safeFilename('...'), 'recovered-file');
assert.equal(safeFilename('holiday.jpg'), 'holiday.jpg');
assert.ok(!errorText(new Error('access-key-is-secret')).includes('access-key-is-secret'));
assert.match(errorText({ name: 'Unauthorized', message: 'secret' }), /credentials/);
assert.deepEqual(providerIds({ provider_ids: ['a', 'a', 'b', 1] }), ['a', 'b']);
assert.equal(healthLabel({ health: 'unknown' }), 'Not yet verified');
assert.equal(healthLabel({ health: 'verified', verified_at_ms: 1 }, 172800000), 'Verification is over a day old');

const handlers = new Map();
const sandbox = {
  URL, Set,
  self: { location: { href: 'https://app.example/kepler/sw.js' }, addEventListener: (type, handler) => handlers.set(type, handler) },
  caches: { open: () => Promise.resolve({ match: async () => ({ shell: true }) }) }
};
vm.runInNewContext(await readFile(new URL('./sw.js', import.meta.url), 'utf8'), sandbox);
const intercepted = (url, { method = 'GET', authorization = false, range = false } = {}) => {
  let called = false;
  handlers.get('fetch')({ request: { method, url, headers: { has: (key) => key === 'Authorization' ? authorization : key === 'Range' ? range : false } }, respondWith: () => { called = true; } });
  return called;
};
assert.equal(intercepted('https://app.example/kepler/'), true);
assert.equal(intercepted('https://app.example/kepler/#library'), true);
assert.equal(intercepted('https://app.example/kepler/index.html'), true);
assert.equal(intercepted('https://app.example/kepler/pkg/kplr_wasm_bg.wasm'), true);
for (const url of ['https://provider.example/objects/file', 'https://app.example/kepler/private.json', 'https://app.example/kepler/objects/a', 'https://app.example/kepler/index.html?token=secret']) assert.equal(intercepted(url), false);
assert.equal(intercepted('https://app.example/kepler/index.html', { method: 'PUT' }), false);
assert.equal(intercepted('https://app.example/kepler/index.html', { authorization: true }), false);
assert.equal(intercepted('https://app.example/kepler/index.html', { range: true }), false);
console.log('Passed: configuration boundaries, secret-safe errors, download names, stale evidence, shell-only service worker.');
