#!/usr/bin/env python3
"""Isolated shipping-binary Progress Sync verification; no live provider/account."""
from pathlib import Path
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import hashlib, json, shutil, threading, time
import sim
OUT=sim.out_dir('verso-i49cr01',clean=True,root='/private/tmp')
ART=sim.ROOT.parent/'Verso Reader Redesign'/'artifacts'/'i49cr01'
ART.mkdir(parents=True,exist_ok=True)
LIB=sim.books(OUT/'Library','selection.epub')
SECRET='synthetic-r01-derived-secret'
BINARY=hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()
shutil.copy2(sim.VERSO,OUT/'verso');sim.VERSO=OUT/'verso'
receipt={'batch':'I4.9.C-R01','binary_sha256':BINARY,'scope':'Shipping Service::new, Store, settings, real EPUB/Reader/verso-book, position FIFO and loopback HTTP servers; synthetic identity only. No provider/device acceptance.','cases':[]}
requests=[];records={};redirect=None;failure=None
class Handler(BaseHTTPRequestHandler):
 def reply(self,code,value):
  body=json.dumps(value).encode();self.send_response(code);self.send_header('Content-Length',str(len(body)));self.end_headers();self.wfile.write(body)
 def do_GET(self):
  user=self.headers.get('x-auth-user');requests.append({'method':'GET','port':self.server.server_port,'path':self.path,'account':user})
  if redirect and self.server.server_port==entry.server_port:
   self.send_response(302);self.send_header('Location',redirect+self.path);self.send_header('Content-Length','0');self.end_headers();return
  if failure:return self.reply(failure,{})
  if self.path.endswith('/users/auth'):return self.reply(200,{'authorized':'OK'})
  value=records.get((user,self.path.rsplit('/',1)[-1]))
  self.reply(200,value or {})
 def do_PUT(self):
  data=json.loads(self.rfile.read(int(self.headers.get('Content-Length','0'))));user=self.headers.get('x-auth-user')
  requests.append({'method':'PUT','port':self.server.server_port,'path':self.path,'account':user,'body':data})
  if failure:return self.reply(failure,{})
  stamp=int(time.time());records[(user,data['document'])]={**data,'timestamp':stamp};self.reply(200,{'timestamp':stamp})
 def log_message(self,*a):pass
def server():
 s=ThreadingHTTPServer(('127.0.0.1',0),Handler);threading.Thread(target=s.serve_forever,daemon=True).start();return s
entry=server();target=server();base=f'http://127.0.0.1:{entry.server_port}'
font={'name':'Literata','file':str(sim.ROOT/'assets/fonts/Literata-Regular.ttf')}
def tap(r):
 if isinstance(r,list):x,y,w,h=r
 else:x,y,w,h=(r[k]for k in ['x','y','w','h'])
 return ['--tap',f'{x+w//2},{y+h//2}']
def row(d,id):return next(r for r in d['rows']if r['id']==id)
def run(name,st,screen=None,steps=(),keep=False):
 png=OUT/(name+'.png')
 sim.run(png,[*steps,'--settle'],st,LIB,size=((1080,1440),300),screen=screen,env={'TZ':'Asia/Ho_Chi_Minh'},log=OUT/(name+'.log'))
 d=json.loads(png.with_suffix('.state.json').read_text())
 assert SECRET not in json.dumps(d)
 if 'pagination'in d:
  assert d['pagination']['fit_error'] is None and not d['pagination']['row_fit_error'],d
 receipt['cases'].append({'name':name,'state':d})
 if keep:shutil.copyfile(png,ART/(name+'.png'))
 return d
def collection(name,st,screen,steps=(),keep=False):
 d=run(name,st,screen,steps,keep);allrows=list(d['rows']);positions={r['id']:list(steps)for r in allrows}
 for page in range(2,d['pages']+1):
  seq=[*steps,*(['--key','next']*(page-1))]
  extra=run(name+f'-page{page}',st,screen,seq)
  allrows+=extra['rows'];positions.update({r['id']:seq for r in extra['rows']})
 return {**d,'rows':allrows,'steps':positions}
def profile(on=False):return {'on':on,'preset':'other','address':base,'username':'reader','key':SECRET,'check':'automatic','send':'automatic'}
st=sim.state(OUT/'state',LIB,{'koreader_progress':False,'check_updates':False,'progress_sync':{'on':False,'preset':'other'}})
# Enter profile through actual editing owners, Save once, then explicit Test while Off.
prefix=[]
d=collection('A-profile-empty',st,'settings/sync-server')
for field,value in [('address',base),('username','reader'),('password','synthetic-password')]:
 prefix=[*d['steps'][field],*tap(row(d,field)['rect']),'--text',value,'--edit','submit']
 d=collection('A-draft-'+field,st,'settings/sync-server',prefix)
run('A-profile-save',st,'settings/sync-server',[*d['steps']['save_profile'],*tap(row(d,'save_profile')['rect'])])
assert json.loads((st/'settings.json').read_text())['progress_sync']['key']==hashlib.md5(b'synthetic-password').hexdigest()
# Inspect saved profile and Test.
d=collection('A-profile-saved',st,'settings/sync-server',keep=True)
p=collection('A-off',st,'settings/progress-sync')
run('A-test-off',st,'settings/progress-sync',[*p['steps']['test'],*tap(row(p,'test')['rect'])],True)
assert any(r['path'].endswith('/users/auth')for r in requests)
assert not json.loads((st/'settings.json').read_text())['progress_sync']['on']
assert not any(r['method']=='PUT'for r in requests)
# Exact-origin challenge; Cancel, Trust, restart, revoke.
redirect=f'http://127.0.0.1:{target.server_port}'
seq=[*p['steps']['test'],*tap(row(p,'test')['rect']),'--settle','--settle','--settle','--settle']
c=run('A-trust-proposed',st,'settings/progress-sync',seq,True)
assert c['overlay']['kind']=='redirect-trust'
assert not any(r['port']==target.server_port for r in requests)
run('A-trust-cancel',st,'settings/progress-sync',[*seq,*tap(c['overlay']['cancel'])])
assert not json.loads((st/'settings.json').read_text())['progress_sync'].get('redirect_origins')
run('A-trust-accepted',st,'settings/progress-sync',[*seq,*tap(c['overlay']['trust']),'--settle'])
assert json.loads((st/'settings.json').read_text())['progress_sync']['redirect_origins']==[redirect]
run('A-trust-restarted',st,'settings/progress-sync',seq)
assert any(r['port']==target.server_port for r in requests)
d=collection('A-profile-trusted',st,'settings/sync-server')
run('A-trust-revoked',st,'settings/sync-server',[*d['steps']['revoke_redirects'],*tap(row(d,'revoke_redirects')['rect'])])
assert not json.loads((st/'settings.json').read_text())['progress_sync']['redirect_origins']
redirect=None
# Establish real local reading history while Off.
run('B-library-index',st,steps=['--settle','--settle'])
assert (st/'library.json').exists()
s=sim.Screen(1080,1440,300)
r=run('B-local-reading-off',st,steps=['--book',str(LIB/'selection.epub'),'--settle','--key','next','--settle'],keep=True)
assert r['screen']=='Reader' and r['presented']
bid=r['book'];local=json.loads((st/'books'/f'{bid}.json').read_text());assert local['position']==r['presented']['position']
assert not any(r['method']=='PUT'for r in requests)
# Replay enablement from the same pre-consent snapshot to locate measured pages.
snapshot=OUT/'before-consent';shutil.copytree(st,snapshot)
def reset():
 shutil.rmtree(st);shutil.copytree(snapshot,st)
p=collection('C-before-enable',st,'settings/progress-sync');sync=row(p,'sync')['rect'];sync={**sync,'x':sync['x']+sync['w']-132,'w':132}
enable=[*tap(sync),'--settle']
reset();first=run('C-consent-disclosed',st,'settings/progress-sync',enable,True)
found=None
for page in range(1,first['pages']+1):
 reset();steps=[*enable,*(['--key','next']*(page-1))];d=run('C-consent-page'+str(page),st,'settings/progress-sync',steps)
 if any(r['id']=='history_accept'for r in d['rows']):found=(steps,row(d,'history_accept')['rect'])
assert found
assert not any(r['method']=='PUT'for r in requests),'interrupted enablement is not upload consent'
reset();run('C-consent-accepted',st,'settings/progress-sync',[*found[0],*tap(found[1]),'--settle','--settle'],True)
q=json.loads((st/'sync-state.json').read_text());assert q['history_consent']
assert any(r['method']=='PUT'and r['account']=='reader'for r in requests)
# Production Reader close/sleep persists pending, uploads, and then pulls a different remote location.
r=run('B-reading-upload',st,steps=['--book',str(LIB/'selection.epub'),'--settle','--key','next','--settle','--sleep','--wake','--settle'],keep=True)
key=next(k for user,k in records if user=='reader')
records[('reader',key)]={'document':key,'progress':'/body[1]/DocFragment[1]/body[1]/p[5]/text()[1].6200','percentage':0.78,'device':'Synthetic phone','device_id':'PHONE','timestamp':1}
r=run('B-remote-offer',st,steps=['--book',str(LIB/'selection.epub'),'--settle','--settle'],keep=True)
assert r['sync_offer']['card'] and not r['sync_offer']['pending_navigation']
card=r['sync_offer']['card'];source=r['presented'];assert card['source_time'].startswith('Reported')
# Each replay starts at the same saved local position, with a protected phone record.
baseline=OUT/'before-go';shutil.copytree(st,baseline)
phone=records[('reader',key)].copy()
def reset_go():
 shutil.rmtree(st);shutil.copytree(baseline,st);records[('reader',key)]=phone.copy()
go=['--book',str(LIB/'selection.epub'),'--settle','--settle',*tap(card['go']),'--settle','--settle']
r=run('B-go-presented',st,steps=go,keep=True)
assert r['presented']['position']!=source['position'] and r['sync_offer']['return']
assert json.loads((st/'books'/f'{bid}.json').read_text())['sync_seen']['record']['position']==phone['progress']
reset_go();menu=[*go,*s.tap(s.w/2,s.h*.92)]
r=run('B-return-menu',st,steps=menu)
(OUT/'return-menu-debug.json').write_text(json.dumps(r,indent=2))
assert r['overlay']=='menu'
return_rect=r['menu_header']['navigation'][1]
reset_go();r=run('B-return-presented',st,steps=[*menu,*tap(return_rect),'--settle'],keep=True)
assert r['presented']['position']==source['position'] and r['sync_offer']['return'] is None,r
# Create durable unsent work through the actual Reader under server failure.
failure=503
run('C-offline-pending',st,steps=['--book',str(LIB/'selection.epub'),'--settle','--key','next','--settle','--sleep','--wake','--settle'],keep=True)
pending_state=json.loads((st/'sync-state.json').read_text())
assert pending_state['pending']
original_account=pending_state['account'];original_pending=pending_state['pending'].copy()
failure=None
# Disable via Settings; persist/restart retains queue metadata and original account partition.
p=collection('C-on-settings',st,'settings/progress-sync')
sync=row(p,'sync')['rect'];sync={**sync,'x':sync['x']+sync['w']-132,'w':132}
run('C-disabled',st,'settings/progress-sync',tap(sync),True)
assert not json.loads((st/'settings.json').read_text())['progress_sync']['on']
before=len(requests);run('C-restart-off',st,steps=['--book',str(LIB/'selection.epub'),'--settle'])
assert len(requests)==before
# Stable account switch and exact-owner retained recovery through real profile Save.
def save_account(name,user):
 prefix=[];d=collection(name+'-profile',st,'settings/sync-server')
 for field,value in [('username',user),('password','synthetic-password')]:
  prefix=[*d['steps'][field],*tap(row(d,field)['rect']),'--edit','clear','--text',value,'--edit','submit']
  d=collection(name+'-draft-'+field,st,'settings/sync-server',prefix)
 run(name+'-save',st,'settings/sync-server',[*d['steps']['save_profile'],*tap(row(d,'save_profile')['rect'])])
 d=collection(name+'-off',st,'settings/progress-sync')
 run(name+'-test-off',st,'settings/progress-sync',[*d['steps']['test'],*tap(row(d,'test')['rect'])])
def enable_without_history(name):
 before=OUT/(name+'-start');shutil.copytree(st,before)
 d=collection(name+'-before',st,'settings/progress-sync');switch=row(d,'sync')['rect'];switch={**switch,'x':switch['x']+switch['w']-132,'w':132}
 prefix=[*tap(switch),'--settle'];first=run(name+'-enable',st,'settings/progress-sync',prefix)
 cancel=None
 for page in range(1,first['pages']+1):
  shutil.rmtree(st);shutil.copytree(before,st)
  steps=[*prefix,*(['--key','next']*(page-1))];d=run(name+'-history-page'+str(page),st,'settings/progress-sync',steps)
  if any(r['id']=='history_cancel'for r in d['rows']):cancel=(steps,row(d,'history_cancel')['rect'])
 assert cancel
 shutil.rmtree(st);shutil.copytree(before,st)
 run(name+'-history-cancel',st,'settings/progress-sync',[*cancel[0],*tap(cancel[1])])
def disable(name):
 d=collection(name+'-before',st,'settings/progress-sync');r=row(d,'sync')['rect'];r={**r,'x':r['x']+r['w']-132,'w':132}
 run(name,st,'settings/progress-sync',tap(r))
start=len(requests)
save_account('C-second-account','second-reader')
second=json.loads((st/'sync-state.json').read_text())
assert second['account']!=original_account and second['retained'][original_account]['pending']==original_pending
assert not second['pending'] and not second['history_consent']
enable_without_history('C-second')
run('C-second-reading',st,steps=['--book',str(LIB/'selection.epub'),'--settle'])
assert not any(r['method']=='PUT'and r['account']=='second-reader'for r in requests[start:])
disable('C-second-disable')
save_account('C-original-restored','reader')
restored=json.loads((st/'sync-state.json').read_text())
assert restored['account']==original_account and restored['pending']==original_pending and restored['history_consent']
start=len(requests)
enable_without_history('C-original')
d=collection('C-original-recovery-ready',st,'settings/progress-sync',keep=True)
run('C-original-recovered',st,'settings/progress-sync',[*d['steps']['actions'],*tap(row(d,'actions')['rect']),'--settle','--settle'],keep=True)
assert any(r['method']=='PUT'and r['account']=='reader'and r['body']['progress']==original_pending[bid]['position']for r in requests[start:])
assert not json.loads((st/'sync-state.json').read_text())['pending']
disable('C-final-off')
# Measured shared Settings and Reader layouts, both fonts/orientations.
for wide in [False,True]:
 for alternate in [False,True]:
  suffix=('-landscape'if wide else'-portrait')+('-literata'if alternate else'-inter')
  settings={'setup_done':True,'koreader_progress':False,'check_updates':False,'orientation':'landscape'if wide else'portrait','ui_font':font if alternate else None,
   'progress_sync':{**profile(False),'address':base+'/deployment/'+'long-prefix/'*12,'username':'synthetic-account-'+'long-name-'*12,'key':SECRET}}
  vs=sim.state(OUT/('visual'+suffix),LIB,settings)
  d=collection('A-long-profile'+suffix,vs,'settings/sync-server',keep=not alternate)
  assert {'address','username','password','save_profile'}<={r['id']for r in d['rows']}
  (vs/'settings.json.tmp').mkdir()
  run('C-profile-save-failure'+suffix,vs,'settings/sync-server',[*d['steps']['save_profile'],*tap(row(d,'save_profile')['rect'])],keep=wide and alternate)
  assert json.loads((vs/'settings.json').read_text())['progress_sync']['key']==SECRET
  (vs/'settings.json.tmp').rmdir()
  collection('C-options'+suffix,vs,'settings/sync-options')
  p=collection('A-long-off'+suffix,vs,'settings/progress-sync')
  redirect='https://' + '.'.join(['longdestination'+str(i)+'x'*38 for i in range(4)])+'.invalid:8443'
  d=run('A-long-destination'+suffix,vs,'settings/progress-sync',[*p['steps']['test'],*tap(row(p,'test')['rect']),'--settle'],keep=wide and alternate)
  assert d['overlay']['kind']=='redirect-trust' and d['overlay']['origin']==redirect
  redirect=None
  rv=sim.state(OUT/('reader-visual'+suffix),LIB,{**settings,'progress_sync':{**profile(True),'send':'manual'}})
  records[('reader',key)]={**phone,'device':'Synthetic phone with a very long device name for measured ellipsis','timestamp':0}
  d=run('B-comparison'+suffix,rv,steps=['--book',str(LIB/'selection.epub'),'--settle','--settle'],keep=True)
  assert d['sync_offer']['card'] and d['sync_offer']['card']['source_time']=='Reading time unavailable'
receipt['account_recovery']={'original_account':original_account,'original_pending':original_pending,'second_account':second,'restored_account':restored,'recovered':json.loads((st/'sync-state.json').read_text())}
receipt['requests']=requests
receipt['final_queue']=json.loads((st/'sync-state.json').read_text())
(ART/'runtime-receipt.json').write_text(json.dumps(receipt,indent=2))
print(json.dumps({'cases':len(receipt['cases']),'binary_sha256':BINARY,'out':str(OUT)}))
