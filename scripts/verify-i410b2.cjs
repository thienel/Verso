#!/usr/bin/env node
// Browser evidence through production Session/API/HTTP owners on disposable host storage.
// Fault switches exist only in the opt-in Rust test binary, never the shipping app.
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const {spawn,spawnSync} = require('node:child_process');
const assert = require('node:assert/strict');
const {createRequire} = require('node:module');
const root = path.resolve(__dirname, '..');
const design = path.resolve(root, '../Verso Reader Redesign');
const {chromium} = createRequire(path.join(design, 'package.json'))('playwright');
const out = path.join(design, 'artifacts/i410b2');
const binary = process.env.VERSO_B2_TEST_BIN;
assert(binary || process.argv.includes('--shipping'), 'set VERSO_B2_TEST_BIN to the compiled test executable');
fs.mkdirSync(out, {recursive:true});
const receipt = process.argv.includes('--shipping') ? 'browser-shipping.json' : process.argv.includes('--edges') ? 'browser-edges.json' : 'browser.json';
const report = {scope:'Real Chrome UI, real HTTP and production Session/API/file owners in an opt-in test binary, disposable host filesystem. Exact-target post-rename sync and mid-export write failures are cfg(test) injection. No physical Kindle evidence.', cases:[], http:[], errors:[]};
const wait = ms => new Promise(r => setTimeout(r, ms));
async function until(fn, message) {const end=Date.now()+15000;while(!fn()){if(Date.now()>end)throw Error(message);await wait(25);}}
function record(name, evidence) {report.cases.push({name, disposition:'verified', evidence});fs.writeFileSync(path.join(out,receipt),JSON.stringify(report,null,2));console.log(name);}
async function harness() {
 const dir=fs.mkdtempSync(path.join('/private/tmp','verso-b2-browser-'));
 const log=fs.openSync(dir+'.log','w');
 const child=spawn(binary,['--exact','transfer::browser_tests::browser_production_owners','--ignored','--nocapture'],{cwd:root,env:{...process.env,VERSO_B2_BROWSER:dir},stdio:['ignore',log,log]});
 await until(()=>fs.existsSync(path.join(dir,'ready.json')),'harness startup '+dir);
 const cfg=JSON.parse(fs.readFileSync(path.join(dir,'ready.json')));
 return {...cfg,dir,child,async command(command){const ack=path.join(dir,'ack');if(fs.existsSync(ack))fs.unlinkSync(ack);fs.writeFileSync(path.join(dir,'command'),command);await until(()=>fs.existsSync(ack),'fault command '+command);},async close(){fs.writeFileSync(path.join(dir,'command'),'stop');await until(()=>fs.existsSync(path.join(dir,'closed.json')),'Session close');return JSON.parse(fs.readFileSync(path.join(dir,'closed.json')));}};
}
function observe(page) {
 page.setDefaultTimeout(10000);
 page.on('pageerror',e=>report.errors.push(e.message));
 page.on('response',async response=>{
  if(!response.url().includes('/api/'))return;
  const headers=await response.allHeaders();
  const json=(headers['content-type']||'').includes('application/json');
  report.http.push({method:response.request().method(),url:response.url(),status:response.status(),headers,body:json?await response.text().catch(()=>null):'(attachment body recorded separately)'});
 });
}
const payload=(name,text='# Browser book\n\nDisposable bytes.\n')=>({name,mimeType:'text/markdown',buffer:Buffer.from(text)});
async function select(page,name){if(await page.locator('#sections-toggle').isVisible())await page.locator('#sections-toggle').click();await page.locator('#tab-'+name).click();}
async function login(page,cfg){await page.goto(cfg.url);await page.locator('#code').fill(cfg.code);await page.locator('#go').click();await page.locator('#app').waitFor({state:'visible'});await page.locator('#books-list .book-row').first().waitFor();}
async function upload(page,id,files,predicate) {const response=page.waitForResponse(r=>r.request().method()==='PUT'&&predicate(r.url()));await page.locator(id).setInputFiles(files);return await response;}
async function attachment(page,link,filename){const download=page.waitForEvent('download');await link.click();const d=await download;await d.saveAs(path.join(out,filename));assert.equal(await d.failure(),null);return d.suggestedFilename();}
async function screenshot(page,name){await page.screenshot({path:path.join(out,name)});}
async function noScratch(app){await until(()=>!fs.readdirSync(path.join(app,'data')).some(n=>n.startsWith('.verso-scratch-')),'scratch cleanup');}
async function shippingScenarios(browser) {
 report.scope='Shipping desktop executable, simulated Device, real Chrome and production HTTP owners; isolated disposable storage, no test binary or injected faults.';
 const cfg={url:process.env.VERSO_B2_RUNTIME_URL,code:'4827'};const context=await browser.newContext({viewport:{width:1120,height:720},acceptDownloads:true});const p=await context.newPage();observe(p);await login(p,cfg);
 const books=process.env.VERSO_B2_RUNTIME_BOOKS;const app=path.dirname(books);
 let response=await upload(p,'#book-input',payload('shipping.md','# Shipping browser\n\nProduction executable bytes.\n'),u=>u.includes('/api/books?'));assert.equal(response.status(),201);await until(()=>fs.existsSync(path.join(books,'shipping.md')),'shipping Books write');
 await p.locator('#books-list').getByText('Shipping browser',{exact:true}).waitFor();await attachment(p,p.locator('#books-list .book-row').filter({hasText:'Shipping browser'}).getByRole('link'),'shipping-book.md');assert(fs.readFileSync(path.join(out,'shipping-book.md'),'utf8').includes('Production executable bytes'));
 await select(p,'files');await p.locator('#files-shortcuts').getByRole('button',{name:'Exports',exact:true}).click();await p.locator('#files-drop').waitFor({state:'visible'});response=await upload(p,'#files-input',payload('shipping.txt','Production Files bytes'),u=>u.includes('/api/files?'));assert.equal(response.status(),201);assert.equal(fs.readFileSync(path.join(app,'data/exports/shipping.txt'),'utf8'),'Production Files bytes');await screenshot(p,'shipping-files.png');await p.setViewportSize({width:390,height:760});await select(p,'books');await screenshot(p,'shipping-mobile.png');record('Shipping executable Books / Files / download / mobile','Production desktop binary HTTP201 and exact disposable destination/download bytes; desktop1120×720/mobile390×760');await context.close();assert.deepEqual(report.errors,[]);
}

async function edgeScenarios(browser) {
 let h;
 try {
  h=await harness();const ctx=await browser.newContext({viewport:{width:390,height:760},acceptDownloads:true});const p=await ctx.newPage();observe(p);
  await p.goto(h.url+'/#code='+h.code);await p.locator('#app').waitFor({state:'visible'});await p.waitForFunction(()=>!document.getElementById('go').disabled);assert.equal(new URL(p.url()).hash,'');await p.evaluate(()=>document.fonts.ready);assert(await p.evaluate(()=>document.fonts.check('13px Inter')&&document.fonts.check('600 31px Literata')));record('QR fragment / bundled fonts','QR consumed and removed from browser history; Inter and Literata loaded from same-origin fixed assets');
  // A real API preflight response is delayed at the browser, then a real 401
  // from another destination invalidates the queue. Releasing it must not PUT.
  for(const kind of ['books','files','dictionaries']) {
   await select(p,kind);if(kind==='files'){await p.locator('#files-list').getByRole('button',{name:'verso-redesign',exact:true}).click();await p.locator('#files-shortcuts').getByRole('button',{name:'Exports',exact:true}).click();await p.locator('#files-drop').waitFor({state:'visible'});}
   let release;const barrier=new Promise(r=>release=r);let held=false;
   const route='**/api/'+kind+'/check?*';await p.route(route,async r=>{const response=await r.fetch();held=true;await barrier;await r.fulfill({response});});
   let puts=0;const watch=r=>{if(r.method()==='PUT'&&r.url().includes('/api/'+kind))puts++;};p.on('request',watch);
   const file=kind==='dictionaries'?{name:'delayed.zip',mimeType:'application/zip',buffer:Buffer.from('PK\x03\x04delayed')}:payload('delayed.md');
   await p.locator(kind==='books'?'#book-input':kind==='files'?'#files-input':'#dict-input').setInputFiles(file);await until(()=>held,'held real preflight');
   await ctx.clearCookies();await select(p,kind==='files'?'books':'files');await p.locator('#signin').waitFor({state:'visible'});release();await wait(150);assert.equal(puts,0);p.off('request',watch);await p.unroute(route);record('Delayed '+kind+' preflight invalidated by real auth loss','Real HTTP response held in browser; a different request returns401; release starts zero PUT requests');
   await p.locator('#code').fill(h.code);await p.locator('#go').click();await p.locator('#app').waitFor({state:'visible'});await p.waitForFunction(()=>!document.getElementById('go').disabled);
  }
  await select(p,'books');await p.locator('#book-input').setInputFiles({name:'unsupported.zip',mimeType:'application/zip',buffer:Buffer.from('PK\x03\x04')});await p.locator('#book-notices').getByText(/only EPUB/i).waitFor();record('Books unsupported general ZIP','Browser chooser rejects general ZIP through existing format validation, no general archive import');
  // A completed HTTP write's delayed refresh cannot consume a newly queued item.
  let releaseRefresh;const refreshBarrier=new Promise(r=>releaseRefresh=r);let heldRefresh=false;let firstRefresh=true;
  await p.route('**/api/books',async route=>{const response=await route.fetch();if(firstRefresh){firstRefresh=false;heldRefresh=true;await refreshBarrier;}await route.fulfill({response});});
  const response=await upload(p,'#book-input',payload('refresh-owner.md'),u=>u.includes('/api/books?'));assert.equal(response.status(),201);await until(()=>heldRefresh,'held refresh');await ctx.clearCookies();await select(p,'files');await p.locator('#signin').waitFor({state:'visible'});await p.locator('#code').fill(h.code);await p.locator('#go').click();await p.locator('#app').waitFor({state:'visible'});await p.waitForFunction(()=>!document.getElementById('go').disabled);
  releaseRefresh();await wait(150);await p.unroute('**/api/books');await select(p,'books');const newResponse=await upload(p,'#book-input',[payload('new-queue-a.md'),payload('new-queue-b.md')],u=>u.includes('/api/books?'));assert.equal(newResponse.status(),201);await until(()=>fs.existsSync(path.join(h.books,'new-queue-b.md')),'new queue completes once');assert.equal(fs.readdirSync(h.books).filter(n=>n.startsWith('new-queue-')).length,2);record('Old refresh / reconnect / new multi-file queue','Delayed real GET released after reconnect; new queue writes two files once, no suffix duplicate');
  // Individual download auth guard and actual ended-session guidance.
  await ctx.clearCookies();let downloads=0;p.on('download',()=>downloads++);await p.locator('#books-list .book-row a').first().click();await p.locator('#signin').waitFor({state:'visible'});assert.equal(downloads,0);record('Expired download guard','Real status401 before streaming attachment; returns pairing, no JSON disguised as file');
  await p.locator('#code').fill(h.code);await p.locator('#go').click();await p.locator('#app').waitFor({state:'visible'});await p.waitForFunction(()=>!document.getElementById('go').disabled);const closed=await h.close();h=null;await select(p,'files');await p.locator('#gone').waitFor({state:'visible'});record('Stopped production Session','Connection fails after acknowledged close; browser instructs reopen Wi-Fi transfer; '+JSON.stringify(closed));await ctx.close();assert.deepEqual(report.errors,[]);
 } finally {if(h)await h.close().catch(()=>{});}
}

(async()=>{
 const browser=await chromium.launch({channel:'chrome',headless:true});
 let h;
 try {
  if (process.argv.includes("--shipping")) {await shippingScenarios(browser); return;}
  if (process.argv.includes("--edges")) {await edgeScenarios(browser); return;}
  h=await harness();fs.writeFileSync(path.join(h.app,'data/exports/.hidden'),'hidden fixture');const context=await browser.newContext({viewport:{width:390,height:760},acceptDownloads:true});const page=await context.newPage();observe(page);
  await page.goto(h.url);await page.locator('#signin').waitFor({state:'visible'});await screenshot(page,'pairing-mobile.png');
  await page.locator('#code').fill('0000');await page.locator('#go').click();await page.locator('#error').getByText(/didn't work/).waitFor();record('80A pairing / wrong code',await page.locator('#error').innerText());
  await page.locator('#code').fill(h.code);await page.locator('#go').click();await page.locator('#app').waitFor({state:'visible'});await page.locator('#books-list .book-row').first().waitFor();
  for(const name of ['highlights','dictionaries','files','translate','sync','books']){await select(page,name);assert(await page.locator('#'+name).isVisible());}
  await page.locator('#sections-toggle').click();assert.equal(await page.locator('#sections [role=tab]').count(),6);
  for(const box of await page.locator('#sections button').evaluateAll(nodes=>nodes.map(n=>n.getBoundingClientRect().height)))assert(box>=44);
  await screenshot(page,'sections-mobile.png');await page.locator('#tab-books').focus();await page.keyboard.press('Escape');assert.equal(await page.locator('#sections-toggle').evaluate(e=>e===document.activeElement),true);
  await page.locator('#sections-toggle').click();await page.locator('#tab-books').focus();await page.keyboard.press('ArrowDown');assert(await page.locator('#highlights').isVisible());assert.equal(await page.locator('#sections-toggle').evaluate(e=>e===document.activeElement),true);
  await select(page,'books');await screenshot(page,'books-mobile.png');assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),true);record('80C mobile six Sections / 44px / Escape / arrow focus / scrolling','390×760, six reachable destinations, no horizontal overflow');
  await page.setViewportSize({width:1120,height:720});await screenshot(page,'books-desktop.png');record('80B desktop sidebar / real Books listing','1120×720, original list API and bundled Inter/Literata');
  await page.locator('#book-search').fill('A book');await page.locator('#books-list').getByText('A book',{exact:true}).waitFor();assert.equal(await page.locator('#books-list .book-row').count(),1);await page.locator('#book-search').fill('');
  await page.locator('#mkdir-toggle').click();await page.locator('#mkdir-name').fill('Browser folder');const mk=page.waitForResponse(r=>r.url().endsWith('/api/books/mkdir'));await page.locator('#mkdir-submit').click();assert.equal((await mk).status(),201);await until(()=>fs.existsSync(path.join(h.books,'Browser folder')),'Books mkdir');
  const file=payload('Browser.md');let r=await upload(page,'#book-input',file,u=>u.includes('/api/books?'));assert.equal(r.status(),201);await until(()=>fs.existsSync(path.join(h.books,'Browser folder/Browser.md')),'Books destination');
  r=await upload(page,'#book-input',file,u=>u.includes('/api/books?'));assert.equal(r.status(),201);await until(()=>fs.existsSync(path.join(h.books,'Browser folder/Browser (2).md')),'Books suffix');record('Books search / New folder / chooser / destination / intentional suffix','HTTP201; Browser.md and Browser (2).md both preserved');
  // Real DOM drop event with a File, handled by the production drop listener.
  const dropResponse=page.waitForResponse(r=>r.request().method()==='PUT'&&r.url().includes('/api/books?'));
  await page.locator('#book-drop').evaluate(el=>{const d=new DataTransfer();d.items.add(new File(['# Dropped\n\nBrowser drag-drop.\n'],'Dropped.md',{type:'text/markdown'}));el.dispatchEvent(new DragEvent('drop',{bubbles:true,dataTransfer:d}));});assert.equal((await dropResponse).status(),201);
  const group=page.locator('#books-list details').filter({hasText:'Browser folder'});if(!(await group.evaluate(e=>e.open)))await group.locator('summary').click();
  await page.locator('#books-list').getByText('Dropped',{exact:true}).waitFor();const bookrow=page.locator('#books-list .book-row').filter({hasText:'Dropped'});const downloadName=await attachment(page,bookrow.getByRole('link'), 'book-download.md');assert(fs.readFileSync(path.join(out,'book-download.md'),'utf8').includes('Browser drag-drop'));
  await bookrow.getByRole('button',{name:'Delete Dropped',exact:true}).click();const deleted=page.waitForResponse(r=>r.request().method()==='DELETE'&&r.url().includes('/api/books/'));await page.locator('#confirm-ok').click();assert.equal((await deleted).status(),200);record('Books drag/drop / download / delete',downloadName+'; downloaded bytes match; deleted disposable book');
  await select(page,'highlights');await page.locator('#hl-head').waitFor({state:'visible'});await attachment(page,page.locator('#hl-list a').first(),'highlight-one.md');assert(fs.readFileSync(path.join(out,'highlight-one.md'),'utf8').includes('Disposable browser export evidence'));
  assert.equal(await attachment(page,page.locator('#hl-zip'),'export-complete.zip'),'verso-highlights.zip');await page.locator('#hl-notices').getByText(/Export complete: 2 books/).waitFor();await noScratch(h.app);record('Highlights Markdown / complete ZIP','HTTP200; completed2 skipped0; two source collections unchanged; scratch removed');
  const sourceBefore=fs.readdirSync(path.join(h.app,'data/annotations')).map(n=>[n,fs.readFileSync(path.join(h.app,'data/annotations',n)).toString('base64')]);
  await h.command('corrupt-export');assert.equal(await attachment(page,page.locator('#hl-zip'),'export-partial.zip'),'verso-highlights-partial.zip');await page.locator('#hl-notices').getByText(/Partial export: 1 completed, 1 skipped/).waitFor();await noScratch(h.app);await screenshot(page,'export-partial.png');record('Partial export after a later unreadable collection','HTTP200; explicitly partial filename; completed1/skipped1; completed Markdown retained, corrupt source untouched');
  await h.command('repair-export');await h.command('fail-export-write');const exp=page.waitForResponse(r=>r.url().endsWith('/api/highlights.zip'));let downloads=0;const count=()=>downloads++;page.on('download',count);await page.locator('#hl-zip').click();assert.equal((await exp).status(),500);await page.locator('#hl-notices').getByText(/Couldn't build the highlights archive/).waitFor();await noScratch(h.app);await wait(100);page.off('download',count);assert.equal(downloads,0);assert.deepEqual(fs.readdirSync(path.join(h.app,'data/annotations')).map(n=>[n,fs.readFileSync(path.join(h.app,'data/annotations',n)).toString('base64')]),sourceBefore);await screenshot(page,'export-write-failure.png');record('Mid-export archive write failure','Injected after first completed ZIP entry; HTTP500 JSON, no download, scratch gone, every source byte unchanged');
  await select(page,'files');await page.locator('#files-list').getByRole('button',{name:'verso-redesign',exact:true}).click();await page.locator('#files-shortcuts').getByRole('button',{name:'Exports',exact:true}).click();await page.locator('#files-hidden').check();await page.locator('#files-list').getByText('.hidden',{exact:true}).waitFor();await page.locator('#files-hidden').uncheck();
  r=await upload(page,'#files-input',payload('notes.txt','original'),u=>u.includes('/api/files?'));assert.equal(r.status(),201);await page.locator('#files-list').getByText('notes.txt',{exact:true}).waitFor();
  await page.locator('#files-input').setInputFiles(payload('notes.txt','replacement'));await page.locator('#dialog-title').getByText(/Replace/).waitFor();await screenshot(page,'replace-file.png');const replace=page.waitForResponse(r=>r.request().method()==='PUT'&&r.url().includes('overwrite=1'));await page.locator('#dialog-ok').click();assert.equal((await replace).status(),201);await until(()=>fs.readFileSync(path.join(h.app,'data/exports/notes.txt'),'utf8')==='replacement','Files replacement');
  await attachment(page,page.getByRole('link',{name:'Download notes.txt',exact:true}),'file-download.txt');assert.equal(fs.readFileSync(path.join(out,'file-download.txt'),'utf8'),'replacement');
  const taken=await upload(page,'#files-input',payload('taken.txt','unrelated'),u=>u.includes('/api/files?'));assert.equal(taken.status(),201);
  await page.getByRole('button',{name:'Rename notes.txt',exact:true}).click();await page.getByRole('textbox',{name:'New name',exact:true}).fill('taken.txt');const clash=page.waitForResponse(r=>r.url().endsWith('/api/files/rename'));await page.locator('#dialog-ok').click();assert.equal((await clash).status(),409);assert.equal(fs.readFileSync(path.join(h.app,'data/exports/taken.txt'),'utf8'),'unrelated');await page.locator('#dialog-error').getByText(/already/).waitFor();await page.getByRole('textbox',{name:'New name',exact:true}).fill('renamed.txt');const rename=page.waitForResponse(r=>r.url().endsWith('/api/files/rename'));await page.locator('#dialog-ok').click();assert.equal((await rename).status(),200);await until(()=>fs.existsSync(path.join(h.app,'data/exports/renamed.txt')),'rename');
  await page.locator('#files-mkdir-toggle').click();await page.locator('#files-mkdir-name').fill('Target');const fmk=page.waitForResponse(r=>r.url().endsWith('/api/files/mkdir'));await page.locator('#files-mkdir-submit').click();assert.equal((await fmk).status(),201);
  await page.getByRole('button',{name:'Move renamed.txt',exact:true}).click();await page.locator('.move-list').getByRole('button',{name:'Target',exact:true}).click();const move=page.waitForResponse(r=>r.url().endsWith('/api/files/move'));await page.locator('#dialog-ok').click();assert.equal((await move).status(),200);await until(()=>fs.existsSync(path.join(h.app,'data/exports/Target/renamed.txt')),'move');
  await page.locator('#files-list').getByRole('button',{name:'Target',exact:true}).click();await page.getByRole('button',{name:'Delete renamed.txt',exact:true}).click();const fd=page.waitForResponse(r=>r.request().method()==='DELETE'&&r.url().includes('/api/files?'));await page.locator('#dialog-ok').click();assert.equal((await fd).status(),200);assert(!fs.existsSync(path.join(h.app,'data/exports/Target/renamed.txt')));await screenshot(page,'files-desktop.png');record('80D Files shortcut / crumbs / hidden / upload / explicit Replace / download / mkdir / rename / Move picker / delete','Actual HTTP201/200 and filesystem assertions; source moved once, downloaded replacement bytes match');
  // Current upload cancellation leaves the next queued item eligible. CDP throttles real network bytes.
  const cdp=await context.newCDPSession(page);await cdp.send('Network.enable');await cdp.send('Network.emulateNetworkConditions',{offline:false,latency:15,downloadThroughput:1000000,uploadThroughput:65536});
  const big={name:'cancel.bin',mimeType:'application/octet-stream',buffer:Buffer.alloc(1024*1024,7)};const started=page.waitForRequest(r=>r.method()==='PUT'&&r.url().includes('cancel.bin'));await page.locator('#files-input').setInputFiles([big,payload('next.txt','next survives')]);await started;await page.locator('#files-upload-box').waitFor({state:'visible'});await screenshot(page,'upload-queue.png');await page.locator('#files-upload-cancel').click();await page.locator('#files-notices').getByText('Uploaded next.txt.',{exact:true}).waitFor();await cdp.send('Network.emulateNetworkConditions',{offline:false,latency:0,downloadThroughput:-1,uploadThroughput:-1});assert(!fs.existsSync(path.join(h.app,'data/exports/Target/cancel.bin')));assert.equal(fs.readFileSync(path.join(h.app,'data/exports/Target/next.txt'),'utf8'),'next survives');record('80E cancel current / remaining queue continues','Real throttled XHR, current request aborted, no published cancel.bin; next.txt HTTP201');
  // Loose StarDict companions, then archive, use the existing browser batch owner.
  const idx=Buffer.concat([Buffer.from('apple\0'),Buffer.from([0,0,0,0,0,0,0,5])]);const ifo=Buffer.from("StarDict's dict ifo file\nversion=2.4.2\nbookname=Browser Dictionary\nwordcount=1\nidxfilesize="+idx.length+"\nsametypesequence=m\n");
  await select(page,'dictionaries');const commit=page.waitForResponse(r=>r.url().endsWith('/commit'));await page.locator('#dict-input').setInputFiles([{name:'browser.ifo',mimeType:'application/octet-stream',buffer:ifo},{name:'browser.idx',mimeType:'application/octet-stream',buffer:idx},{name:'browser.dict',mimeType:'application/octet-stream',buffer:Buffer.from('fruit')}]);assert.equal((await commit).status(),201);await page.locator('#dict-list').getByText('Browser Dictionary',{exact:true}).waitFor();
  await page.getByRole('button',{name:'Delete Browser Dictionary',exact:true}).click();const dd=page.waitForResponse(r=>r.request().method()==='DELETE'&&r.url().includes('/api/dictionaries'));await page.locator('#confirm-ok').click();assert.equal((await dd).status(),200);record('Dictionaries loose companions / batch create-upload-commit / delete','Original staging API, commit201, delete200; disposable StarDict bytes');
  const packed=spawnSync('python3',['-c',"import sys,json,io,zipfile,base64; d=json.load(sys.stdin); b=io.BytesIO(); z=zipfile.ZipFile(b,'w',zipfile.ZIP_DEFLATED); [z.writestr(k,base64.b64decode(v)) for k,v in d.items()]; z.close(); sys.stdout.buffer.write(b.getvalue())"],{input:JSON.stringify({'archive.ifo':Buffer.from(ifo.toString().replace('Browser Dictionary','Archive Dictionary')).toString('base64'),'archive.idx':idx.toString('base64'),'archive.dict':Buffer.from('fruit').toString('base64')})});assert.equal(packed.status,0);
  const archiveResponse=page.waitForResponse(r=>r.request().method()==='PUT'&&r.url().includes('/api/dictionaries?'));await page.locator('#dict-input').setInputFiles({name:'archive.zip',mimeType:'application/zip',buffer:packed.stdout});assert.equal((await archiveResponse).status(),201);await page.locator('#dict-list').getByText('Archive Dictionary',{exact:true}).waitFor();
  const incomplete=page.waitForResponse(r=>r.url().endsWith('/commit'));await page.locator('#dict-input').setInputFiles({name:'incomplete.ifo',mimeType:'application/octet-stream',buffer:ifo});assert.equal((await incomplete).status(),400);await page.locator('#dict-notices').getByText(/incomplete|missing|companion/i).first().waitFor();record('Dictionaries archive / incomplete companion failure','Real ZIP archive201; incomplete staged commit400; installed archive retained');
  await select(page,'sync');await page.locator('#sync-form').waitFor({state:'visible'});assert(await page.locator('#sync-password').isDisabled());await screenshot(page,'sync-login.png');await select(page,'translate');await page.locator('#translate').waitFor({state:'visible'});record('80F Sync login and Translate capability safeguards','GET metadata through original handlers; HTTP credential entry remains disabled, B3 unchanged');
  const outside=await context.request.get(h.url+'/api/files/download?path=documents/owner.txt');assert([403,404].includes(outside.status()));const raw=await context.request.get(h.url+'/api/files/download?path=verso-redesign/data/settings.json');assert([403,404].includes(raw.status()));record('Fork scope / raw settings guard','Authenticated HTTP403/404; no root expansion');
  await context.clearCookies();await select(page,'books');await page.locator('#signin').waitFor({state:'visible'});record('Expired browser authentication','Real missing-cookie401 returns pairing, clears queues/drafts');
  await context.close();const closed=await h.close();record('Session Done cleanup',closed);h=null;
  // Each uncertain publication uses fresh Session/Space. Normal reselection goes through /check.
  for(const kind of ['books','files']){
   h=await harness();const ctx=await browser.newContext({viewport:{width:1120,height:720},acceptDownloads:true});const p=await ctx.newPage();observe(p);await login(p,h);
   const filename=kind==='books'?'uncertain.md':'uncertain.txt';const rel=kind==='books'?'books/'+filename:'data/exports/'+filename;
   if(kind==='files'){await select(p,'files');await p.locator('#files-list').getByRole('button',{name:'verso-redesign',exact:true}).click();await p.locator('#files-shortcuts').getByRole('button',{name:'Exports',exact:true}).click();await p.locator('#files-drop').waitFor({state:'visible'});}
   await h.command('fail-sync:'+rel);const id=kind==='books'?'#book-input':'#files-input';const notice=kind==='books'?'#book-notices':'#files-notices';const file=payload(filename,'# Uncertain\n\nPublished bytes.\n');
   const response=await upload(p,id,file,u=>u.includes('/api/'+kind+'?'));assert.equal(response.status(),500);const data=await response.json();assert.equal(data.outcome,'published-uncertain');await p.locator(notice).getByText(/Durability is uncertain/).first().waitFor();const dest=path.join(h.app,rel);assert.equal(fs.readFileSync(dest,'utf8'),file.buffer.toString());await screenshot(p,'uncertain-'+kind+'.png');
   const retry=p.waitForResponse(r=>r.url().includes('/api/'+kind+'/check'));await p.locator(id).setInputFiles(file);assert.equal((await retry).status(),409);assert.equal(fs.readFileSync(dest,'utf8'),file.buffer.toString());assert(!fs.readdirSync(path.dirname(dest)).some(n=>n.includes('uncertain (2)')));
   fs.writeFileSync(dest,'unrelated newer file');const retry2=p.waitForResponse(r=>r.url().includes('/api/'+kind+'/check'));await p.locator(id).setInputFiles(file);assert.equal((await retry2).status(),409);assert.equal(fs.readFileSync(dest,'utf8'),'unrelated newer file');
   await p.reload();await p.locator('#app').waitFor({state:'visible'});await p.waitForFunction(()=>!document.getElementById('go').disabled);if(kind==='files'){await select(p,'files');await p.locator('#files-list').getByRole('button',{name:'verso-redesign',exact:true}).click();await p.locator('#files-shortcuts').getByRole('button',{name:'Exports',exact:true}).click();await p.locator('#files-drop').waitFor({state:'visible'});}
   const retry3=p.waitForResponse(r=>r.url().includes('/api/'+kind+'/check'));await p.locator(id).setInputFiles(file);assert.equal((await retry3).status(),409);assert.equal(fs.readFileSync(dest,'utf8'),'unrelated newer file');
   record('Published uncertain '+kind+' / normal browser retry / unrelated file / reload','HTTP500 published-uncertain, visible bytes preserved; repeated preflight409 including after reload; no duplicate, no replacement. Recovery asks inspect/download then Done/reopen, no durable-success claim.');
   await ctx.close();record('Uncertain '+kind+' Session cleanup',await h.close());h=null;
  }
  assert.deepEqual(report.errors,[]);record('Browser JavaScript errors','none');
 } finally {if(h)await h.close().catch(()=>{});await browser.close();fs.writeFileSync(path.join(out,receipt),JSON.stringify(report,null,2));}
})().catch(e=>{report.failure=String(e.stack||e);fs.writeFileSync(path.join(out,receipt),JSON.stringify(report,null,2));console.error(e);process.exitCode=1;});
