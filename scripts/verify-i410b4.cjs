// B4 cases reuse the B2 browser/Session harness and evidence helpers.
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
module.exports = async function ({browser,harness,observe,login,select,attachment,screenshot,noScratch,record,report,until,upload,payload,out}) {
 let h;
 try {
  h=await harness();
  const ctx=await browser.newContext({viewport:{width:1120,height:720},acceptDownloads:true});
  const p=await ctx.newPage();observe(p);let downloads=0;p.on('download',()=>downloads++);
  await login(p,h);await p.waitForFunction(()=>!document.getElementById('go').disabled);
  assert.equal(await p.locator('#sections [role=tab]').count(),6);
  await select(p,'files');await p.locator('#files-shortcuts').getByRole('button',{name:'Reports',exact:true}).click();
  await p.locator('#files-list').getByText(/No report exists here yet/).waitFor();
  record('No reports / generation guidance','Absent Reports directory retains Reports shortcut and explains Settings → Help; six destinations');
  const dir=path.join(h.app,'reports');fs.mkdirSync(dir);
  const canaries=['old-password-canary','current-key-canary','escaped-secret-canary','SSH-PRIVATE-MATERIAL','Personal-Book-Title'];
  const names=['report-20261216-120000.txt','crash-20260101-010000.txt','report-20260202-020000.txt'];
  const original=new Map();
  names.forEach((name,i)=>{const text=`Verso ${name.startsWith('crash')?'crash':'problem'} report - format ${[3,1,2][i]}\n${canaries.join(' ')}\n[2026-12-16T10:00:00.000Z ERROR verso::store::position] saving position: No space left (os error 28) ${canaries.join(' ')}\nfatal signal: SIGSEGV (11) code=1 (SEGV_MAPERR)\n  #0 verso+0x1234\n`;fs.writeFileSync(path.join(dir,name),text);original.set(name,text);});
  fs.writeFileSync(path.join(dir,'diagnostics.txt'),'Raw optional attachment '+canaries.join(' '));
  await p.locator('#files-shortcuts').getByRole('button',{name:'Reports',exact:true}).click();
  await p.locator('#files-list').getByText(names[0],{exact:true}).waitFor();
  assert(!(await p.locator('#files-list .book-row').filter({hasText:'diagnostics.txt'}).innerText()).includes('projected copy'));
  await screenshot(p,'reports-desktop.png');
  const historyBefore=await p.evaluate(()=>({length:history.length,url:location.href}));
  for(const name of names) {
   const saved='projected-'+name;
   assert.equal(await attachment(p,p.getByRole('link',{name:'Download projected copy of '+name,exact:true}),saved),saved);
   const bytes=fs.readFileSync(path.join(out,saved),'utf8');
   assert(bytes.includes('event=position-save cause=disk-full'));
   for(const secret of canaries)assert(!bytes.includes(secret));
   assert.equal(fs.readFileSync(path.join(dir,name),'utf8'),original.get(name));
   await p.locator('#files-notices').getByText(/Report copy received/).waitFor();await noScratch(h.app);
   assert.equal(await p.evaluate(()=>document.activeElement.getAttribute('aria-label')),'Download projected copy of '+name);
  }
  assert.deepEqual(await p.evaluate(()=>({length:history.length,url:location.href})),historyBefore);
  record('Download focus / Back history','Prevented attachment navigation preserves source link focus, URL and browser history length through three complete copies; no extra history destination');
  record('Current format3 / legacy1 / legacy2 report copies','Real authenticated HTTP200 + complete Blob then browser save; named projected copies retain typed fault, omit synthetic credentials, preserve exact history, no scratch. Legacy headers confer no trust.');
  await p.setViewportSize({width:390,height:760});await screenshot(p,'reports-mobile.png');
  assert(await p.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
  const before=downloads;
  await p.getByRole('link',{name:'Check report availability for diagnostics.txt',exact:true}).click();
  await p.locator('#files-notices').getByText(/requires local review/).waitFor();assert.equal(downloads,before);
  fs.writeFileSync(path.join(dir,names[0]),'Unknown format\n'+canaries.join(' '));
  await p.getByRole('link',{name:'Download projected copy of '+names[0],exact:true}).click();
  await p.locator('#files-notices').getByText(/format requires further review/).waitFor();assert.equal(downloads,before);
  fs.writeFileSync(path.join(dir,names[0]),original.get(names[0]));
  await h.command('fail-report:'+names[0]);
  await p.getByRole('link',{name:'Download projected copy of '+names[0],exact:true}).click();
  await p.locator('#files-notices').getByText(/Report projection failed/).waitFor();assert.equal(downloads,before);await noScratch(h.app);
  await screenshot(p,'report-failure-mobile.png');
  record('Unsupported attachment / unsupported format / projection failure','Actual production415/415 and cfg(test) projector500; actionable local-review/retry copy, no attachment/download, original bytes preserved, scratch cleaned');
  // Browser fault only: actual native projection is fetched, then the body is
  // deliberately shortened. Production handler and disk remain untouched.
  await p.route('**/api/files/download?*',async route=>{const response=await route.fetch();const body=await response.body();await route.fulfill({response,body:body.subarray(0,80),headers:{...response.headers(),'content-length':String(body.length)}});});
  await p.getByRole('link',{name:'Download projected copy of '+names[0],exact:true}).click();
  await p.locator('#files-notices').getByText(/Report download did not finish/).waitFor();assert.equal(downloads,before);await p.unroute('**/api/files/download?*');
  record('Partial browser body is never completion','Native response fetched, browser transport shortened by Playwright route; Content-Length mismatch prevents Blob download and yields explicit incomplete feedback. This is browser fault injection, not real radio interruption.');
  await select(p,'books');await h.command('fail-sync:books/uncertain-b4.md');
  const file=payload('uncertain-b4.md','# Uncertain B4\n\nPublished bytes.\n');
  assert.equal((await upload(p,'#book-input',file,u=>u.includes('/api/books?'))).status(),500);
  await p.locator('#upload-pause').waitFor({state:'visible'});
  await p.locator('#book-notices button[aria-label=Dismiss]').first().click();
  assert((await p.locator('#upload-pause').innerText()).includes('tap Done and reopen'));
  assert(!(await p.locator('#upload-pause').innerText()).includes(h.dir));
  await p.reload();await p.locator('#upload-pause').waitFor({state:'visible'});await p.waitForFunction(()=>!document.getElementById('go').disabled);
  await select(p,'files');await p.locator('#files-shortcuts').getByRole('button',{name:'Reports',exact:true}).click();
  await attachment(p,p.getByRole('link',{name:'Download projected copy of '+names[0],exact:true}),'repeat.txt');
  assert((await p.locator('#upload-pause').innerText()).includes('Durability is uncertain'));
  const check='/api/books/check?'+new URLSearchParams({folder:h.books,name:'new-b4.md',size:'12'});
  assert.equal((await ctx.request.get(h.url+check)).status(),409);
  const dict=await ctx.request.get(h.url+'/api/dictionaries/check?name=x.zip&size=4');assert.equal(dict.status(),409);
  assert.equal((await ctx.request.get(h.url+'/api/files/check?path=verso-redesign/data/exports/x.txt&size=4')).status(),409);
  await p.evaluate(()=>scrollTo(0,0));
  assert((await p.locator('#upload-pause').boundingBox()).y<760);
  await screenshot(p,'uncertainty-recovery-mobile.png');
  record('Dismiss / reload / Reports preserve uncertainty recovery','Actual post-rename injected sync500 sets original Space latch; dismiss only removes transient notice; persistent session recovery survives reload and successful report download; Books/Files/Dictionaries checks409; no absolute paths in banner');
  for(const endpoint of ['translate','sync']){const r=await ctx.request.put(h.url+'/api/'+endpoint,{headers:{'X-Verso-Request':'1'},data:endpoint==='translate'?{provider:'deepl',api_key:'synthetic-forbidden-key'}:{address:'https://sync.invalid',username:'test',password:'synthetic-forbidden-password'}});assert.equal(r.status(),403);}
  record('Report retrieval independent of credential / SSH restriction','Successful copies with empty synthetic account/key and no authorized_keys; DeepL nonempty key and Sync PUT still403');
  await h.command('reopen');assert.equal((await ctx.request.get(h.url+'/api/status')).status(),401);
  await p.reload();await p.locator('#signin').waitFor({state:'visible'});await p.locator('#code').fill(h.code);await p.locator('#go').click();await p.locator('#app').waitFor({state:'visible'});await p.waitForFunction(()=>!document.getElementById('go').disabled);assert(await p.locator('#upload-pause').isHidden());
  record('Acknowledged Session reopen resets recovery with incumbent Space','Old cookie401; new login hides pause; report history remains unchanged; reload alone did not clear pause');
  await select(p,'files');await p.locator('#files-shortcuts').getByRole('button',{name:'Reports',exact:true}).click();
  await h.command('hold-report:'+names[0]);
  await p.getByRole('link',{name:'Download projected copy of '+names[0],exact:true}).click();
  await until(()=>fs.existsSync(path.join(h.dir,'report-started')),'projection pending');
  const pendingDownloads=downloads;
  for(let i=0;i<32;i++){const r=await fetch(h.url+'/api/login',{method:'POST',headers:{'X-Verso-Request':'1','Content-Type':'application/json'},body:JSON.stringify({code:h.code})});assert.equal(r.status,200);await r.text();}
  await h.command('release-report');await p.locator('#signin').waitFor({state:'visible'});assert.equal(downloads,pendingDownloads);await noScratch(h.app);
  record('Actual auth eviction during report preparation','32 incumbent successful logins evict oldest browser token; paused real HTTP projector returns401, pairing shown, no late download, scratch removed');
  await p.locator('#code').fill(h.code);await p.locator('#go').click();await p.locator('#app').waitFor({state:'visible'});await p.waitForFunction(()=>!document.getElementById('go').disabled);
  await select(p,'files');await p.locator('#files-shortcuts').getByRole('button',{name:'Reports',exact:true}).click();
  fs.rmSync(path.join(h.dir,'report-started'),{force:true});await h.command('hold-report:'+names[0]);
  await p.getByRole('link',{name:'Download projected copy of '+names[0],exact:true}).click();await until(()=>fs.existsSync(path.join(h.dir,'report-started')),'second projection pending');
  const stopDownloads=downloads;await h.close();h=null;await p.locator('#gone').waitFor({state:'visible'});assert.equal(downloads,stopDownloads);
  record('Stop pending report / actual Session cleanup','Production Session Stop closes sockets, cancels pending projector and joins; ended-session screen, no late download. Host/fake radio; physical PPW5 remains gated.');
  await ctx.close();assert.deepEqual(report.errors,[]);
 } finally {if(h)await h.close().catch(()=>{});}
};
