import { test, expect } from '@playwright/test';
import { readFile } from 'node:fs/promises';
import AxeBuilder from '@axe-core/playwright';
const TOKEN='synthetic_browser_token';
const CLIENT='synthetic-client-123.apps.googleusercontent.com';
const bytes=Buffer.from('Synthetic Drive browser exact bytes.\n\0\xff');
async function idle(page){await expect(page.locator('body')).not.toHaveAttribute('aria-busy','true');}
async function fakeGoogle(context, {ignoreCas=false,cancel=false,expires=3600,shared=null,slowObjects=false}={}) {
  await context.route('**/public-config.json',route=>route.fulfill({contentType:'application/json',body:JSON.stringify({google_client_id:CLIENT})}));
  const objects=shared || new Map();const calls=[];let seq=0;let rejectToken=false;let signinLoads=0;
  await context.route('https://accounts.google.com/gsi/client',async route=>{
    signinLoads++;
    const callback = cancel ? "options.error_callback({type:'popup_closed'})" : `options.callback({access_token:'${TOKEN}',expires_in:${expires},scope:'https://www.googleapis.com/auth/drive.file'})`;
    await route.fulfill({contentType:'text/javascript',body:`globalThis.google={accounts:{oauth2:{hasGrantedAllScopes:()=>true,initTokenClient:options=>({requestAccessToken:()=>${callback}})}}};`});
  });
  await context.route('https://www.googleapis.com/**',async route=>{
    const req=route.request(),url=new URL(req.url()),method=req.method();
    const headers={'access-control-allow-origin':'*','access-control-allow-headers':'authorization,content-type,if-match','access-control-allow-methods':'GET,POST,PUT,DELETE,OPTIONS'};
    const send=(status,body,raw=false)=>route.fulfill({status,headers,contentType:raw?'application/octet-stream':'application/json',body:raw?body:JSON.stringify(body)});
    if(method==='OPTIONS')return send(204,'');
    expect(req.headers().authorization).toBe(`Bearer ${TOKEN}`);
    calls.push({method,path:url.pathname});
    if(rejectToken)return send(401,{error:{errors:[{reason:'authError'}]}});
    if(url.pathname.endsWith('/generateIds')) {
      let id; do {id=`browser_native_${++seq}`;} while(objects.has(id));
      return send(200,{ids:[id]});
    }
    if(method==='GET' && url.pathname==='/drive/v2/files') {
      const appdata=url.searchParams.get('spaces')==='appDataFolder';
      const items=[...objects.values()].filter(o=>appdata ? o.spaces?.includes('appDataFolder') && o.title==='kplr-bootstrap-v1.json' : o.mimeType==='application/vnd.google-apps.folder').map(o=>({id:o.id}));
      return send(200,{items});
    }
    if(method==='POST') {
      let metadata,data=Buffer.alloc(0);
      if(url.pathname.startsWith('/upload/')) {
        const body=req.postDataBuffer();const boundary=req.headers()['content-type'].split('boundary=')[1];
        const start=body.indexOf('\r\n\r\n')+4,end=body.indexOf(`\r\n--${boundary}\r\n`);
        metadata=JSON.parse(body.subarray(start,end).toString());
        const second=end+Buffer.byteLength(`\r\n--${boundary}\r\n`);
        const payload=body.indexOf('\r\n\r\n',second)+4;
        data=body.subarray(payload,body.length-Buffer.byteLength(`\r\n--${boundary}--\r\n`));
      } else metadata=JSON.parse(req.postData());
      if(slowObjects && metadata.properties?.some(p=>p.key==='kplr-role'&&p.value==='object')) await new Promise(resolve=>setTimeout(resolve,1800));
      if(objects.has(metadata.id))return send(409,{});
      objects.set(metadata.id,{...metadata,parents:metadata.parents||[{id:'root'}],spaces:metadata.parents?.[0]?.id==='appDataFolder'?['appDataFolder']:['drive'],labels:{trashed:false},etag:'"1"',data});
      return send(200,{id:metadata.id,etag:'"1"'});
    }
    const id=url.pathname.split('/').pop(),object=objects.get(id);
    if(!object)return send(404,{});
    const tag=req.headers()['if-match'];
    if(method==='GET'&&url.searchParams.get('alt')==='media'&&tag)return send(412,{});
    if(tag&&tag!==object.etag&&!ignoreCas)return send(412,{});
    if(method==='GET') {
      if(url.searchParams.get('alt')==='media')return send(200,object.data,true);
      const {data,...metadata}=object;return send(200,metadata);
    }
    if(method==='PUT') {
      expect(tag).toBeTruthy();object.data=req.postDataBuffer();object.etag=`"${Number(object.etag.replaceAll('"',''))+1}"`;
      return send(200,{id,etag:object.etag});
    }
    if(method==='DELETE') {objects.delete(id);return send(204,'');}
    return send(400,{});
  });
  return {objects,calls,get signinLoads(){return signinLoads;},expire(){rejectToken=true;},renew(){rejectToken=false;}};
}
async function authorize(page){
  await page.locator('#google-load').click();await idle(page);
  await page.locator('#google-authorize').click();await idle(page);
  await expect(page.locator('#google-auth-state')).toContainText('Authorized until');
}
async function prepare(page,fixture){
  await page.goto('/?developer=1#connect');
  expect(fixture.signinLoads).toBe(0);
  await page.locator('#connect-method').selectOption('google');
  await page.locator('#google-client-id').fill(CLIENT);
  await authorize(page);
  await page.locator('#connection-consent').check();
  await page.locator('#google-write-consent').check();
  await page.locator('#connect-submit').click();await idle(page);
  expect(fixture.objects.size).toBe(0);
  await expect(page.locator('#google-plan')).toBeVisible();
  const download=page.waitForEvent('download');await page.locator('#google-plan-export').click();
  const kit=await readFile(await (await download).path());
  expect(kit.toString()).not.toContain(TOKEN);
  await page.locator('#google-plan-confirm').check();
  return kit;
}

test('Drive PWA create, exact recovery, token-free kit, reload and reauthorize using real WASM',async({page,context},info)=>{
  const fixture=await fakeGoogle(context);const errors=[];page.on('pageerror',e=>errors.push(e.message));page.on('dialog',d=>d.accept());
  const kit=await prepare(page,fixture);
  // A fresh page can finish a reserved plan without generating a replacement key/ID.
  await page.reload();await page.goto('/?developer=1#connect');
  await page.locator('#kit-file').setInputFiles({name:'prepared.json',mimeType:'application/json',buffer:kit});
  await page.locator('#connect-intent').selectOption('finish');
  await authorize(page);
  await page.locator('#connection-consent').check();await page.locator('#google-write-consent').check();
  const a11y=await new AxeBuilder({page}).withTags(['wcag2a','wcag2aa','wcag21aa']).analyze();expect(a11y.violations.map(v=>v.id)).toEqual([]);
  await page.locator('#connect-submit').click();await idle(page);
  await expect(page.locator('#file-list')).toContainText('A clean start');
  expect(fixture.objects.size).toBe(2); // folder/catalog; qualification probe was cleaned
  await page.locator('#upload-open').click();
  await expect(page.locator('#redundancy')).toHaveValue('single');
  await expect(page.locator('#redundancy option[value=resilient]')).toHaveJSProperty('disabled',true);
  await page.locator('#upload-files').setInputFiles({name:'drive-fixture.bin',mimeType:'application/octet-stream',buffer:bytes});
  await page.locator('#upload-submit').click();await idle(page);
  await expect(page.locator('#upload-dialog')).toBeHidden();
  await page.getByRole('button',{name:/drive-fixture.bin/}).click();
  await page.getByRole('button',{name:'Verify stored file'}).click();await idle(page);
  await expect(page.locator('#file-details')).toContainText('1 of 1 pieces');
  const download=page.waitForEvent('download');await page.getByRole('button',{name:'Recover & download'}).click();
  expect(await readFile(await (await download).path())).toEqual(bytes);await idle(page);
  await page.getByRole('button',{name:'Close file details'}).click();
  await page.getByRole('link',{name:'Recovery',exact:true}).click();
  const exported=page.waitForEvent('download');await page.locator('#export-kit').click();
  const saved=await readFile(await (await exported).path());expect(saved.toString()).not.toContain(TOKEN);expect(JSON.parse(saved)).toEqual(JSON.parse(kit));
  await page.locator('#kit-confirm').check();
  await page.reload();await page.goto('/?developer=1#connect');
  await page.locator('#kit-file').setInputFiles({name:'drive-kit.json',mimeType:'application/json',buffer:kit});
  await authorize(page);
  await page.locator('#connection-consent').check();await page.locator('#google-write-consent').check();
  await page.locator('#connect-submit').click();await idle(page);
  await expect(page.locator('#file-list')).toContainText('drive-fixture.bin');
  const before=fixture.objects.size;
  fixture.expire();await page.locator('#refresh').click();await idle(page);
  await expect(page.locator('#notice')).toContainText('rejected access');
  await expect(page.locator('#session-state')).toContainText('reauthorization needed');
  await expect(page.locator('#upload-open')).toBeDisabled();
  expect(fixture.objects.size).toBe(before);
  fixture.renew();
  await page.goto('/?developer=1#connect');
  await page.locator('#kit-file').setInputFiles({name:'drive-kit.json',mimeType:'application/json',buffer:kit});
  await authorize(page);
  await page.locator('#connection-consent').check();await page.locator('#google-write-consent').check();
  await page.locator('#connect-submit').click();await idle(page);
  await expect(page.locator('#file-list')).toContainText('drive-fixture.bin');
  await expect(page.locator('#upload-open')).toBeEnabled();
  expect(fixture.objects.size).toBe(before);
  await page.setViewportSize({width:390,height:844});
  await page.screenshot({path:info.outputPath('drive-library-mobile.png'),fullPage:true});
  expect(await page.evaluate(()=>[localStorage.length,sessionStorage.length])).toEqual([0,0]);
  const cached=await page.evaluate(async()=> (await Promise.all((await caches.keys()).map(async k=>(await(await caches.open(k)).keys()).map(r=>r.url)))).flat());
  expect(cached.every(u=>!u.includes('googleapis.com')&&!u.includes('accounts.google.com'))).toBeTruthy();
  expect(errors).toEqual([]);
});

test('authorization cancellation never reserves IDs or creates objects',async({page,context})=>{
  const fixture=await fakeGoogle(context,{cancel:true});
  await page.goto('/?developer=1#connect');await page.locator('#connect-method').selectOption('google');
  await page.locator('#google-client-id').fill(CLIENT);
  await page.locator('#google-load').click();await idle(page);
  await page.locator('#google-authorize').click();await idle(page);
  await expect(page.locator('#notice')).toContainText('cancelled');
  expect(fixture.calls).toHaveLength(0);
  await expect(page.locator('#connect-submit')).toBeDisabled();
});

test('expired authorization blocks connection before API requests',async({page,context})=>{
  const fixture=await fakeGoogle(context,{expires:61});
  await page.clock.install();
  await page.goto('/?developer=1#connect');await page.locator('#connect-method').selectOption('google');
  await page.locator('#google-client-id').fill(CLIENT);await authorize(page);
  await page.clock.fastForward(32_000);
  await expect(page.locator('#google-auth-state')).toContainText('expired');
  await expect(page.locator('#connect-submit')).toBeDisabled();
  expect(fixture.calls).toHaveLength(0);
});

test('normal Google flow discovers private key across fresh devices without recovery UI',async({page,context,browser},info)=>{
  const fixture=await fakeGoogle(context);page.on('dialog',d=>d.accept());
  await page.goto('/#connect');
  await expect(page.locator('#normal-connect')).toBeVisible();
  await expect(page.locator('#connect-form')).toBeHidden();
  await expect(page.getByRole('link',{name:'Jobs',exact:true})).toBeHidden();
  await expect(page.getByRole('link',{name:'Recovery',exact:true})).toHaveCount(0);
  await page.locator('#normal-consent').check();
  await page.locator('#normal-google').click();await idle(page);
  await page.locator('#normal-google').click();await idle(page);
  await expect(page.locator('#file-list')).toContainText('A clean start');
  await expect(page.locator('#refresh')).toBeHidden();
  await expect(page.locator('#lock')).toBeHidden();
  const bootstrap=[...fixture.objects.values()].find(o=>o.title==='kplr-bootstrap-v1.json');
  expect(bootstrap.spaces).toEqual(['appDataFolder']);
  const key=JSON.parse(bootstrap.data.toString()).key;
  expect(JSON.parse(bootstrap.data.toString()).initialized).toBe(true);
  await page.locator('#upload-open').click();
  await page.locator('#importance').fill('28');
  await expect(page.locator('#importance-value')).toHaveText('28 / 100');
  await expect(page.locator('#replaceable-suggestion')).toBeVisible();
  await page.locator('#replaceable').check();
  await page.locator('#importance').fill('50');
  await expect(page.locator('#replaceable-control')).toBeHidden();
  await expect(page.locator('#replaceable')).not.toBeChecked();
  await page.locator('#importance').fill('28');
  await expect(page.locator('#replaceable-control')).toBeVisible();
  await page.locator('#replaceable').check();
  await page.locator('#upload-files').setInputFiles({name:'cross-device.bin',mimeType:'application/octet-stream',buffer:bytes});
  await page.locator('#upload-submit').click();await idle(page);
  await expect(page.locator('#upload-dialog')).toBeHidden();
  const apiBeforeReload=fixture.calls.length;
  await page.reload();await idle(page);
  await expect(page.locator('#session-state')).toHaveText('Not connected');
  expect(fixture.calls.length).toBe(apiBeforeReload);
  await page.goto('/#connect');
  await page.locator('#normal-google').click();await idle(page);
  await expect(page.locator('#file-list')).toContainText('cross-device.bin');
  const prefs=await page.evaluate(async()=>{
    const {rememberedGoogle}=await import('./device-state.js');return rememberedGoogle();
  });
  expect(prefs).toEqual({clientId:CLIENT,connectedBefore:true});
  expect(JSON.stringify(prefs)).not.toContain(key);expect(JSON.stringify(prefs)).not.toContain(TOKEN);
  const second=await browser.newContext();
  try {
    await fakeGoogle(second,{shared:fixture.objects});
    const other=await second.newPage();await other.goto('/#connect');
    await other.locator('#normal-consent').check();await other.locator('#normal-google').click();await idle(other);
    await other.locator('#normal-google').click();await idle(other);
    await expect(other.locator('#file-list')).toContainText('cross-device.bin');
    await other.getByRole('button',{name:/cross-device.bin/}).click();
    await expect(other.locator('#file-details')).toContainText('28 / 100 · replaceable');
    const download=other.waitForEvent('download');await other.getByRole('button',{name:'Recover & download'}).click();
    expect(await readFile(await(await download).path())).toEqual(bytes);await idle(other);
    await other.keyboard.press('Escape');
    await expect(other.getByRole('link',{name:'Activity',exact:true})).toHaveCount(0);
    await other.getByRole('button',{name:/Notifications/}).click();
    await expect(other.getByRole('dialog',{name:'Notifications'})).toBeVisible();
    await other.getByText('Diagnostics',{exact:true}).click();
    await other.getByRole('button',{name:'Review diagnostics',exact:true}).click();await idle(other);
    await expect(other.locator('#activity-diagnostics-text')).toContainText('recorded files');
    await expect(other.locator('#activity-diagnostics-text')).not.toContainText('"files":');
    await other.getByRole('button',{name:'Save report to this library'}).click();await idle(other);
    await expect(other.locator('#activity-list')).toContainText('Diagnostic summary saved');
    const notifications=await other.locator('#activity-list > section').count();
    expect(notifications).toBeGreaterThan(0);
    await other.getByRole('button',{name:'Dismiss notification',exact:true}).first().click();
    await expect(other.locator('#activity-list > section')).toHaveCount(notifications-1);
    const a11y=await new AxeBuilder({page:other}).withTags(['wcag2a','wcag2aa','wcag21aa']).analyze();expect(a11y.violations.map(v=>v.id)).toEqual([]);
    await other.setViewportSize({width:390,height:844});await other.screenshot({path:info.outputPath('normal-activity.png'),fullPage:true});
    await other.getByRole('button',{name:'Close notifications'}).click();
    // Missing catalog restores authenticated metadata, never an empty replacement.
    const identity=JSON.parse(bootstrap.data.toString()).drive;
    expect(fixture.objects.has(identity.recovery_id)).toBeTruthy();
    fixture.objects.delete(identity.catalog_id);
    await other.reload();await idle(other);await other.goto('/#connect');
    await other.locator('#normal-google').click();await idle(other);
    await expect(other.locator('#file-list')).toContainText('cross-device.bin');
    await expect(other.locator('#file-list')).toContainText('Not yet verified');
    // A present but corrupt catalog is preserved, not overwritten by an older copy.
    fixture.objects.get(identity.catalog_id).data=Buffer.from('corrupt fixture');
    await other.reload();await idle(other);await other.goto('/#connect');
    await other.locator('#normal-google').click();await idle(other);
    await expect(other.locator('#notice')).toContainText('no replacement key or empty catalog');
    expect(fixture.objects.get(identity.catalog_id).data.toString()).toBe('corrupt fixture');
    // Neither source present: refuse initialization despite the saved key.
    fixture.objects.delete(identity.catalog_id);fixture.objects.delete(identity.recovery_id);
    await other.reload();await idle(other);await other.goto('/#connect');
    await other.locator('#normal-google').click();await idle(other);
    await expect(other.locator('#notice')).toContainText('no replacement key or empty catalog');
    expect(fixture.objects.has(identity.catalog_id)).toBe(false);
  } finally {await second.close();}
});

test('slow upload keeps progress in front and cancellation skips remaining files',async({page,context})=>{
  await fakeGoogle(context,{slowObjects:true});await page.goto('/#connect');
  await page.locator('#normal-consent').check();await page.locator('#normal-google').click();await idle(page);
  await page.locator('#normal-google').click();await idle(page);
  await page.locator('#upload-open').click();
  await page.locator('#upload-files').setInputFiles([{name:'first.bin',mimeType:'application/octet-stream',buffer:bytes},{name:'second.bin',mimeType:'application/octet-stream',buffer:bytes}]);
  await page.locator('#upload-submit').click();
  await expect(page.locator('#operation-dialog')).toBeVisible();
  await expect(page.getByRole('progressbar',{name:'Operation in progress'})).toBeVisible();
  await page.locator('#operation-cancel').click();await idle(page);
  await expect(page.locator('#operation-dialog')).toBeHidden();
  await page.getByRole('button',{name:'Close upload'}).click();
  await expect(page.locator('#file-list')).toContainText('first.bin');
  await expect(page.locator('#file-list')).not.toContainText('second.bin');
  await expect(page.locator('#notice')).toContainText('Operation stopped');
});

test('Drive safety failure cannot initialize catalog or upload',async({page,context})=>{
  const fixture=await fakeGoogle(context,{ignoreCas:true});
  await prepare(page,fixture);
  await page.locator('#connect-submit').click();await idle(page);
  await expect(page.locator('#notice')).toContainText('Catalog writes remain disabled');
  await expect(page.locator('#upload-open')).toBeHidden();
  expect(fixture.objects.size).toBe(1); // dedicated folder only, unsafe probe removed
  expect([...fixture.objects.values()].every(o=>o.mimeType==='application/vnd.google-apps.folder')).toBeTruthy();
});
