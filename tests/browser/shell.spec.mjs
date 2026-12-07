import { test, expect } from '@playwright/test';
import { readFile, writeFile } from 'node:fs/promises';

test('new release offers explicit update and preserves remembered device data', async ({page}) => {
  const source = await readFile('dist/sw.js','utf8');
  try {
  await page.goto('/');
  await page.evaluate(async()=>{await navigator.serviceWorker.ready;const {rememberGoogle}=await import('./device-state.js');await rememberGoogle('synthetic-update-client.apps.googleusercontent.com');});
  await page.reload();
  await page.waitForFunction(()=>Boolean(navigator.serviceWorker.controller));
  await writeFile('dist/sw.js', source.replace(/const CACHE = '[^']+';/,"const CACHE = 'kplr-shell-update-fixture';"));
  await page.evaluate(async()=>{const r=await navigator.serviceWorker.getRegistration();await r.update();});
  await page.getByRole('button',{name:/Notifications/}).click();
  await expect(page.locator('#update-notice')).toBeVisible();
  await page.getByRole('button',{name:'Reload to update'}).click();
  await page.waitForFunction(async()=>{const names=await caches.keys();return names.includes('kplr-shell-update-fixture');});
  await expect(page.getByRole('heading',{name:'Your library'})).toBeVisible();
  const preference=await page.evaluate(async()=>{const {rememberedGoogle}=await import('./device-state.js');return rememberedGoogle();});
  expect(preference.clientId).toBe('synthetic-update-client.apps.googleusercontent.com');
  } finally { await writeFile('dist/sw.js', source); }
});

test('Pages index redirect remains usable on controlled online and offline reloads', async ({page,context}) => {
  await page.goto('/');
  const cached = await page.evaluate(async () => {
    await navigator.serviceWorker.ready;
    const names=await caches.keys();
    const cache=await caches.open(names.find(name=>name.startsWith('kplr-shell-')));
    const response=await cache.match(new URL('./index.html',location.href).href);
    return {redirected:response.redirected,status:response.status};
  });
  expect(cached).toEqual({redirected:true,status:200});
  await page.reload();
  await page.waitForFunction(()=>Boolean(navigator.serviceWorker.controller));
  await page.reload();
  await expect(page.getByRole('heading',{name:'Your library'})).toBeVisible();
  await context.setOffline(true);
  await page.reload();
  await expect(page.getByRole('heading',{name:'Your library'})).toBeVisible();
  await expect(page.locator('#offline')).toBeVisible();
});
