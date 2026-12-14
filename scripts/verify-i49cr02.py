#!/usr/bin/env python3
"""Focused R02 shipping owners, isolated synthetic HTTP/EPUB, incumbent sim helper."""
from pathlib import Path
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import hashlib,json,shutil,threading,time
import sim
OUT=sim.out_dir('verso-i49cr02',clean=True,root='/private/tmp')
ART=sim.ROOT.parent/'Verso Reader Redesign/artifacts/i49cr02';ART.mkdir(parents=True,exist_ok=True)
LIB=sim.books(OUT/'Library','selection.epub')
record={'progress':'/body[1]/DocFragment[1]/body[1]/p[5]/text()[1].6200','percentage':0.65,'device':'Synthetic phone','device_id':'PHONE','timestamp':0}
original=record.copy();requests=[];failure=None;change_on_get=None;get_count=0
class Handler(BaseHTTPRequestHandler):
 def reply(self,code,obj):
  data=json.dumps(obj).encode();self.send_response(code);self.send_header('Content-Length',str(len(data)));self.end_headers();self.wfile.write(data)
 def do_GET(self):
  global get_count,record
  if not self.path.endswith('/users/auth'):
   get_count+=1
   if get_count==change_on_get:record={**record,'progress':'/remote-changed-during-review','timestamp':2}
  requests.append({'method':'GET','path':self.path});self.reply(200,{'authorized':'OK'} if self.path.endswith('/users/auth') else record)
 def do_PUT(self):
  global record
  data=json.loads(self.rfile.read(int(self.headers['Content-Length'])));requests.append({'method':'PUT','body':data})
  if failure:self.reply(failure,{});return
  record={**data,'timestamp':1};self.reply(200,{'timestamp':1})
 def log_message(self,*a):pass
server=ThreadingHTTPServer(('127.0.0.1',0),Handler);threading.Thread(target=server.serve_forever,daemon=True).start()
base=f'http://127.0.0.1:{server.server_port}'
receipt={'batch':'I4.9.C-R02','binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'cases':[],'scope':'Service::new, real EPUB/Reader/position FIFO/Settings/shared confirmation and loopback kosync; no real accounts/devices.'}
shutil.copy2(sim.VERSO,OUT/'verso');sim.VERSO=OUT/'verso'
st=OUT/'state'
def tap(r):
 x,y,w,h=r if isinstance(r,list) else [r[k]for k in ['x','y','w','h']]
 return ['--tap',f'{x+w//2},{y+h//2}']
def seed(font='inter',wide=False,long=False):
 global record,get_count,change_on_get
 record=original.copy();requests.clear();get_count=0;change_on_get=None
 shutil.rmtree(st,ignore_errors=True);shutil.copytree(OUT/'baseline',st)
 settings=json.loads((st/'settings.json').read_text());settings.update(library_folders=[str(LIB)],orientation='landscape' if wide else 'portrait')
 settings['ui_font']=None if font=='inter' else {'name':'Literata','file':str(sim.ROOT/'assets/fonts/Literata-Regular.ttf')}
 settings['progress_sync']={'on':True,'preset':'other','address':base+('/a-very-long-synthetic-reference-destination'*6 if long else ''),'username':'reader'+('-long-identity'*12 if long else ''),'key':'synthetic-r02','check':'automatic','send':'manual'}
 (st/'settings.json').write_text(json.dumps(settings));(st/'sync-state.json').unlink(missing_ok=True)
 for p in (st/'books').glob('*.json'):
  b=json.loads(p.read_text());b.pop('sync_seen',None);p.write_text(json.dumps(b))
def run(name,steps,wide=False,keep=False):
 png=OUT/(name+'.png');sim.run(png,[*steps,'--settle','--settle'],st,LIB,size=((1440,1080) if wide else (1080,1440),300),env={'TZ':'Asia/Ho_Chi_Minh'},log=OUT/(name+'.log'))
 d=json.loads(png.with_suffix('.state.json').read_text());receipt['cases'].append({'name':name,'state':d})
 if keep:shutil.copy2(png,ART/png.name)
 return d
openbook=['--book',str(LIB/'selection.epub'),'--settle','--settle']
sim.state(st,LIB,{'koreader_progress':False,'check_updates':False,'progress_sync':{'on':False}})
run('fixture-local',openbook)
for p in (st/'books').glob('*.json'):
 b=json.loads(p.read_text());b.update(position='/body[1]/DocFragment[1]/body[1]/p[5]/text()[1].3137',progress=4200);p.write_text(json.dumps(b))
shutil.copytree(st,OUT/'baseline')
seed();d=run('offer',openbook)
card=d['sync_offer']['card'];stay=[*openbook,*tap(card['stay']),'--settle']
d=run('stay',stay);assert not d['sync_offer']['card']
wide=False
drawer=[*stay,'--swipe','540,2,540,700','--settle'];d=run('drawer',drawer);(OUT/'drawer-debug.json').write_text(json.dumps(d,indent=2));print('drawer ready',flush=True)
# Continue discovery using actual captured control bounds; no extra production entry point.
(OUT/'receipt-partial.json').write_text(json.dumps(receipt,indent=2))
settings=[*drawer,*tap(d['drawer']['settings']),'--settle'];d=run('settings',settings);print('settings ready',flush=True)
def row(d,id):return next(r for r in d['rows']if r['id']==id)
reading=[*settings,*tap(row(d,'reading')['rect']),'--settle'];d=run('reading',reading);print('reading ready',flush=True)
for page in range(1,d['pages']+1):
 seq=[*reading,*(['--key','next']*(page-1))]
 d=run('reading-'+str(page),seq)
 if any(r['id']=='progress_sync' for r in d['rows']):break
else:raise AssertionError('Progress sync row missing')
syncpage=[*seq,*tap(row(d,'progress_sync')['rect']),'--settle'];d=run('syncpage',syncpage);print('syncpage ready',flush=True)
for page in range(1,d['pages']+1):
 seq=[*syncpage,*(['--key','next']*(page-1))];d=run('syncpage-'+str(page),seq)
 if any(r['id']=='actions'for r in d['rows']):break
manual=[*seq,*tap(row(d,'actions')['rect']),'--settle','--settle'];d=run('confirmation',manual,keep=True);print('confirmation',d.get('sync_confirmation'),flush=True)
assert d['sync_confirmation'],d
cancel=[*manual,*tap(d['sync_confirmation']['cancel'])];d=run('cancel',cancel)
assert all(r['method']!='PUT'for r in requests)
d=run('send-proposed',manual);send=[*manual,*tap(d['sync_confirmation']['confirm']),'--settle'];d=run('sent',send,keep=True)
assert any(r['method']=='PUT'for r in requests)
assert record['progress']!=original['progress'] and not d['sync_confirmation']
receipt['successful_requests']=requests.copy();receipt['successful_record']=record.copy()
# Each replay follows the same actual controls. Change on the fourth progress GET:
# open pull, manual flush GET, manual pull GET, then confirmed Send's recheck.
seed();get_count=0;change_on_get=4
before=original.copy();d=run('remote-changed',send,keep=True)
assert all(r['method']!='PUT'for r in requests),requests
assert json.loads((st/'sync-state.json').read_text())['pending']
assert not d['sync_confirmation']
receipt['changed_remote_requests']=requests.copy()
seed();failure=503
d=run('upload-failed',send,keep=True)
assert any(r['method']=='PUT'for r in requests)
assert record==original and json.loads((st/'sync-state.json').read_text())['pending']
assert '503' in str(d.get('transient_notice')) or '503' in json.dumps(d),d
failure=None;requests.clear();d=run('restart-pending',openbook)
assert json.loads((st/'sync-state.json').read_text())['pending']
assert all(r['method']!='PUT'for r in requests)
receipt['requests']=requests;receipt['final_record']=record
(ART/'runtime-receipt.json').write_text(json.dumps(receipt,indent=2)+'\n')
print('PASS',len(receipt['cases']),flush=True)
