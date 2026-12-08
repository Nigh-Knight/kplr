import { test, expect } from '@playwright/test';
import { readFile, writeFile } from 'node:fs/promises';

test('new release waits for every tab and automatically preserves device state', async ({page,context}) => {
  const source = await readFile('dist/sw.js','utf8');
  try {
  await page.goto('/');
  await page.evaluate(async()=>{await navigator.serviceWorker.ready;const {rememberGoogle}=await import('./device-state.js');await rememberGoogle('synthetic-update-client.apps.googleusercontent.com');});
  await page.reload();
  await page.waitForFunction(()=>Boolean(navigator.serviceWorker.controller));
  const busyTab=await context.newPage();
  await busyTab.goto('/');
  await busyTab.evaluate(async()=>{
    const {watchForUpdates}=await import('./updates.js');
    await watchForUpdates({available:()=>{},reload:()=>{},unavailable:()=>{},canUpdate:()=>false});
  });
  await writeFile('dist/sw.js', source.replace(/const CACHE = '[^']+';/,"const CACHE = 'kplr-shell-update-fixture';"));
  await page.evaluate(async()=>{const r=await navigator.serviceWorker.getRegistration();await r.update();});
  await page.getByRole('button',{name:/Notifications/}).click();
  await expect(page.locator('#update-notice')).toBeVisible();
  await page.getByRole('button',{name:'Update now if safe'}).click();
  await expect(page.locator('#update-feedback')).toContainText('Another kplr tab');
  expect(await page.evaluate(async()=>Boolean((await navigator.serviceWorker.getRegistration()).waiting))).toBe(true);
  await page.evaluate(()=>window.beforeAutomaticUpdate=true);
  await busyTab.close();
  // No second click: the idle auto-update tick activates the waiting release.
  await page.waitForFunction(()=>!window.beforeAutomaticUpdate, null, {timeout:25000});
  expect(await page.evaluate(async()=>Boolean((await navigator.serviceWorker.getRegistration()).waiting))).toBe(false);
  await expect(page.getByRole('heading',{name:'Your library'})).toBeVisible();
  const preference=await page.evaluate(async()=>{const {rememberedGoogle}=await import('./device-state.js');return rememberedGoogle();});
  expect(preference.clientId).toBe('synthetic-update-client.apps.googleusercontent.com');
  } finally { await writeFile('dist/sw.js', source); }
});

test('first-installed open window also reloads automatically for a later release',async({page})=>{
  const source=await readFile('dist/sw.js','utf8');
  try {
    await page.goto('/');
    await page.evaluate(async()=>{await navigator.serviceWorker.ready;window.firstWindowMarker=true;});
    // Deliberately no reload: the first installing worker may not control this window.
    await writeFile('dist/sw.js',source.replace(/const CACHE = '[^']+';/,"const CACHE = 'kplr-shell-first-window-update';"));
    await page.evaluate(async()=>{await(await navigator.serviceWorker.getRegistration()).update();});
    await page.waitForFunction(()=>!window.firstWindowMarker,null,{timeout:25000});
    await expect(page.getByRole('heading',{name:'Your library'})).toBeVisible();
    expect(await page.evaluate(async()=>Boolean((await navigator.serviceWorker.getRegistration()).waiting))).toBe(false);
  } finally {await writeFile('dist/sw.js',source);}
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
