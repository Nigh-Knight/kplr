import { test, expect } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';
import { spawn, execFileSync } from 'node:child_process';
import { mkdtemp, readFile, readdir, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import assert from 'node:assert/strict';

const binary = path.resolve('target/debug/kplr');
let server, root, configPath, serviceUrl;
const source = Buffer.from('Synthetic browser fixture.\n\x00 Exact bytes: αβγ.\n');

async function startStore() {
  server = spawn(binary, ['dev-server', '--data', path.join(root, 'store'), '--port', '0']);
  serviceUrl = await new Promise((resolve, reject) => {
    let output = '';
    const timer = setTimeout(() => reject(new Error('Local test service startup timed out')), 15000);
    server.stderr.on('data', data => {
      output += data.toString();
      const match = output.match(/http:\/\/127\.0\.0\.1:\d+/);
      if (match) { clearTimeout(timer); resolve(match[0]); }
    });
    server.on('exit', code => { clearTimeout(timer); reject(new Error(`Local test service exited ${code}`)); });
  });
}
function cli(...args) {
  return execFileSync(binary, ['--config', configPath, ...args], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
}
async function idle(page) { await expect(page.locator('body')).not.toHaveAttribute('aria-busy', 'true'); }
async function openFile(page, name) { await page.getByRole('button', { name: new RegExp(name) }).click(); await expect(page.locator('#file-dialog')).toBeVisible(); }
async function checkA11y(page) {
  const results = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze();
  expect(results.violations.map(v => ({ id: v.id, impact: v.impact, nodes: v.nodes.map(n => n.target) }))).toEqual([]);
}

test.beforeAll(async () => {
  root = await mkdtemp(path.join(tmpdir(), 'kplr-browser-'));
  configPath = path.join(root, 'client.json');
  await startStore();
  cli('init', '--dev-url', serviceUrl);
});
test.afterAll(async () => {
  if (server && server.exitCode === null) {
    const stopped = new Promise(resolve => server.once('exit', resolve));
    server.kill('SIGINT');
    await stopped;
  }
  await rm(root, { recursive: true, force: true });
});

test('real Core and loopback service: PWA, CLI, recovery, jobs, offline and mobile', async ({ page, context }, testInfo) => {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('dialog', dialog => dialog.accept());
  await page.goto('/');
  await expect(page.locator('#build-error')).toBeHidden();
  await expect(page.getByRole('heading', { name: 'Your library' })).toBeVisible();
  await page.screenshot({ path: testInfo.outputPath('desktop-welcome.png'), fullPage: true });
  await checkA11y(page);
  await page.getByRole('link', { name: 'Connect storage' }).click();
  await page.locator('#kit-file').setInputFiles(configPath);
  await expect(page.locator('#kit-preview')).toContainText('Review the destinations');
  await page.locator('#connection-consent').check();
  await expect(page.locator('#connect-submit')).toBeEnabled();
  await page.locator('#connect-submit').click();
  await expect(page.locator('#file-list')).toContainText('A clean start');
  await idle(page);
  await page.getByRole('button', { name: 'Add files' }).click();
  await page.locator('#upload-files').setInputFiles({ name: 'browser-fixture.bin', mimeType: 'application/octet-stream', buffer: source });
  await page.locator('#upload-submit').click();
  await expect(page.locator('#upload-dialog')).not.toBeVisible();
  await idle(page);
  await expect(page.locator('#file-list')).toContainText('browser-fixture.bin');
  assert.match(cli('list'), /browser-fixture.bin/);
  await openFile(page, 'browser-fixture.bin');
  await page.getByRole('button', { name: 'Verify stored file' }).click();
  await expect(page.locator('#file-details')).toContainText('Recoverable at this check');
  await idle(page);
  await checkA11y(page);
  const downloadPromise = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Recover & download' }).click();
  const download = await downloadPromise;
  assert.deepEqual(await readFile(await download.path()), source);
  await idle(page);
  await page.getByText('Rename file', { exact: true }).click();
  await page.getByRole('textbox', { name: 'File name', exact: true }).fill('renamed-fixture.bin');
  await page.getByRole('button', { name: 'Save name' }).click();
  await expect(page.locator('#file-title')).toHaveText('renamed-fixture.bin');
  await idle(page);
  await page.getByText('Schedule a provider move', { exact: true }).click();
  await page.getByRole('button', { name: 'Schedule move', exact: true }).click();
  await expect(page).toHaveURL(/#jobs$/);
  await idle(page);
  for (let i = 0; i < 4; i++) { await page.locator('#run-jobs').click(); await idle(page); }
  await expect(page.locator('#job-list')).toContainText('Complete · recorded');
  assert.match(cli('jobs'), /Complete/);

  await page.getByRole('link', { name: 'Recovery', exact: true }).click();
  await page.locator('#backup').click();
  await idle(page);
  await expect(page.locator('#backup-state')).toContainText('Last catalog-copy evidence');
  await page.locator('#diagnostics').click();
  await idle(page);
  const diagnostics = await page.locator('#diagnostics-text').innerText();
  const config = JSON.parse(await readFile(configPath, 'utf8'));
  assert(!diagnostics.includes(config.key));
  assert(!diagnostics.includes('renamed-fixture.bin'));
  assert(!diagnostics.includes(serviceUrl));
  const kitDownload = page.waitForEvent('download');
  await page.locator('#export-kit').click();
  const kit = await kitDownload;
  assert.equal(JSON.parse(await readFile(await kit.path(), 'utf8')).key, config.key);
  await page.locator('#kit-confirm').check();

  // Both interfaces use the same durable catalog and can recover the same file.
  const id = cli('list').split('\n').find(line => line.includes('renamed-fixture.bin')).split('\t')[0];
  const output = path.join(root, 'native-recovered.bin');
  cli('recover', id, '--output', output);
  assert.deepEqual(await readFile(output), source);
  // Deliberately remove one local fixture piece after rotation. No live provider mutation.
  const providerRoot = path.join(root, 'store', 'local-b', 'kplr-v1', 'objects');
  const objectId = (await readdir(providerRoot))[0];
  const pieceDir = path.join(providerRoot, objectId, '0');
  const piece = (await readdir(pieceDir))[0];
  await rm(path.join(pieceDir, piece));
  await page.getByRole('link', { name: 'Library', exact: true }).click();
  await openFile(page, 'renamed-fixture.bin');
  await page.getByRole('button', { name: 'Verify stored file' }).click();
  await expect(page.locator('#file-details')).toContainText('2 of 3 pieces');
  await idle(page);
  await page.getByRole('button', { name: 'Close file details' }).click();
  await expect(page.locator('#file-list')).toContainText('Degraded');

  for (const width of [390, 320, 768, 1440]) {
    await page.setViewportSize({ width, height: 844 });
    await expect(page.locator('#file-list')).toBeVisible();
    const overflow = await page.evaluate(() => ({ width: innerWidth, scroll: document.documentElement.scrollWidth, elements: [...document.querySelectorAll('body *')].filter(el => el.getBoundingClientRect().right > innerWidth + 1 && el.getBoundingClientRect().width).map(el => ({ tag: el.tagName, id: el.id, class: el.className, right: el.getBoundingClientRect().right })).slice(0, 12) }));
    expect(overflow.scroll, JSON.stringify(overflow)).toBeLessThanOrEqual(width);
    await page.screenshot({ path: testInfo.outputPath(`library-${width}.png`), fullPage: true });
  }
  await page.setViewportSize({ width: 390, height: 844 });
  await checkA11y(page);
  await context.setOffline(true);
  await expect(page.locator('#offline')).toBeVisible();
  await page.locator('#refresh').click();
  await idle(page);
  await expect(page.locator('#notice')).toContainText('offline');
  await context.setOffline(false);
  await page.locator('#refresh').click();
  await idle(page);
  await page.evaluate(async () => { await navigator.serviceWorker.ready; });
  await page.reload();
  await expect(page.locator('#session-state')).toHaveText('Not connected');
  await page.waitForFunction(() => Boolean(navigator.serviceWorker.controller));
  await context.setOffline(true);
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Your library' })).toBeVisible();
  await expect(page.locator('#offline')).toBeVisible();
  expect(await page.evaluate(() => [localStorage.length, sessionStorage.length])).toEqual([0, 0]);
  const cacheUrls = await page.evaluate(async () => (await Promise.all((await caches.keys()).map(async key => (await (await caches.open(key)).keys()).map(req => req.url)))).flat());
  expect(cacheUrls.every(url => !url.includes('/stores/') && !url.includes('client.json'))).toBeTruthy();
  await context.setOffline(false);
  expect(errors).toEqual([]);
});
