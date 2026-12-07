import { test, expect } from '@playwright/test';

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
