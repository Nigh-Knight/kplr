import { test, expect } from '@playwright/test';
import { readFile } from 'node:fs/promises';
import AxeBuilder from '@axe-core/playwright';
const TOKEN='synthetic_browser_token';
const CLIENT='synthetic-client-123.apps.googleusercontent.com';
const bytes=Buffer.from('Synthetic Drive browser exact bytes.\n\0\xff');
async function idle(page){await expect(page.locator('body')).not.toHaveAttribute('aria-busy','true');}
async function fakeGoogle(context, {ignoreCas=false,cancel=false,expires=3600}={}) {
  const objects=new Map();const calls=[];let seq=0;let rejectToken=false;let signinLoads=0;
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
    if(url.pathname.endsWith('/generateIds'))return send(200,{ids:[`browser_native_${++seq}`]});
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
      if(objects.has(metadata.id))return send(409,{});
      objects.set(metadata.id,{...metadata,parents:metadata.parents||[{id:'root'}],labels:{trashed:false},etag:'"1"',data});
      return send(200,{id:metadata.id,etag:'"1"'});
    }
    const id=url.pathname.split('/').pop(),object=objects.get(id);
    if(!object)return send(404,{});
    const tag=req.headers()['if-match'];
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
  await page.goto('/#connect');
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
  await page.reload();await page.goto('/#connect');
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
  await page.reload();await page.goto('/#connect');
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
  await page.goto('/#connect');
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
  await page.goto('/#connect');await page.locator('#connect-method').selectOption('google');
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
  await page.goto('/#connect');await page.locator('#connect-method').selectOption('google');
  await page.locator('#google-client-id').fill(CLIENT);await authorize(page);
  await page.clock.fastForward(32_000);
  await expect(page.locator('#google-auth-state')).toContainText('expired');
  await expect(page.locator('#connect-submit')).toBeDisabled();
  expect(fixture.calls).toHaveLength(0);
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
