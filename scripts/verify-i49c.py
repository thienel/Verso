#!/usr/bin/env python3
"""Gated production UI evidence, separate from deterministic worker/protocol tests."""
from pathlib import Path
import hashlib, json, shutil, subprocess
import sim
OUT=sim.out_dir('verso-i49c',clean=True,root='/private/tmp')
ART=sim.ROOT.parent/'Verso Reader Redesign'/'artifacts'/'i49c'; ART.mkdir(parents=True,exist_ok=True)
LIB=sim.books(OUT/'Library','selection.epub')
BINARY=hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()
RECEIPT={'batch':'I4.9.C','binary_sha256':BINARY,'provenance':'Production desktop binary, gated constructor; isolated synthetic settings and local book. No network Sync or provider/physical acceptance. Worker/fault/protocol tests are separate.','cases':[]}
SECRET='synthetic-i49c-private-derived-key'
font={'name':'Literata','file':str(sim.ROOT/'assets/fonts/Literata-Regular.ttf')}
def tap(r):
 return ['--tap',f"{r['x']+r['w']//2},{r['y']+r['h']//2}"]
def row(r,id):return next(x for x in r['rows']if x['id']==id)
def run(name,st,screen,steps=(),keep=False):
 assert hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()==BINARY
 png=OUT/(name+'.png')
 sim.run(png,[*steps,'--settle'],st,LIB,size=((1080,1440),300),screen=screen,log=OUT/(name+'.log'))
 data=json.loads(png.with_suffix('.state.json').read_text())
 assert SECRET not in json.dumps(data)
 assert data['pagination']['fit_error'] is None and data['pagination']['row_fit_error'] is False, data['pagination']
 for item in data['rows']:
  for rect in [item['rect'],item['row']]:
   assert rect['x']>=0 and rect['y']>=0 and rect['w']>=0 and rect['h']>=0
 RECEIPT['cases'].append({'name':name,'state':data})
 if keep:shutil.copyfile(png,ART/(name+'.png'))
 return data
def collection(name,st,screen,keep=False):
 first=run(name,st,screen,keep=keep)
 rows=list(first['rows']); positions={item['id']:[]for item in rows}
 for page in range(2,first['pages']+1):
  steps=['--key','next']*(page-1)
  extra=run(name+f'-page{page}',st,screen,steps)
  assert extra['page']==page
  rows.extend(extra['rows']);positions.update({item['id']:steps for item in extra['rows']})
 return {**first,'rows':rows,'row_steps':positions}
for wide in [False,True]:
 for alternate in [False,True]:
  suffix=('-wide'if wide else'-portrait')+('-literata'if alternate else'-inter')
  base={'setup_done':True,'koreader_progress':False,'check_updates':False,'orientation':'landscape'if wide else'portrait','ui_font':font if alternate else None}
  profile={'on':True,'preset':'other','address':'http://synthetic.invalid:8087/deployment/very-long-protocol-prefix/reading-progress','username':'synthetic-account-with-a-long-display-name','key':SECRET}
  st=sim.state(OUT/('state'+suffix),LIB,{**base,'progress_sync':profile})
  page=collection('sync-on'+suffix,st,'settings/progress-sync',keep=not wide and not alternate)
  assert row(page,'sync')['value']=='On'
  assert not row(page,'test')['enabled'] and not row(page,'actions')['enabled']
  assert 'unavailable' in row(page,'actions')['note'].lower()
  assert row(page,'options')['value'] in [None,'']
  # Production gate does not create or rewrite queue state.
  assert not (st/'sync-state.json').exists()
  switch=row(page,'sync')['rect']; switch={**switch,'x':switch['x']+switch['w']-132,'w':132}
  off=run('sync-off'+suffix,st,'settings/progress-sync',tap(switch),keep=wide and alternate)
  assert row(off,'sync')['value']=='Off'
  assert {'server','options','test'}<={r['id']for r in off['rows']}
  assert not json.loads((st/'settings.json').read_text())['progress_sync']['on']
  assert not (st/'sync-state.json').exists()
  server=collection('server-long-http'+suffix,st,'settings/sync-server',keep=not wide and not alternate)
  assert all(r['id']!='test'for r in server['rows'])
  assert any(r['id']=='http_warning'for r in server['rows'])
  options=collection('options'+suffix,st,'settings/sync-options')
  assert {'check_on_open','check_on_wake','send_every','wifi'}<={r['id']for r in options['rows']}
  # Real file-system failure through existing profile transaction owner.
  (st/'settings.json.tmp').mkdir()
  failure=run('server-failed-save'+suffix,st,'settings/sync-server',server['row_steps']['save_profile']+tap(row(server,'save_profile')['rect']),keep=wide and alternate)
  assert json.loads((st/'settings.json').read_text())['progress_sync']['key']==SECRET
  assert not (st/'sync-state.json').exists()
  (st/'settings.json.tmp').rmdir()
  retry=run('server-retry-save'+suffix,st,'settings/sync-server',server['row_steps']['save_profile']+tap(row(server,'save_profile')['rect']))
  assert not (st/'sync-state.json').exists()
  assert json.loads((st/'settings.json').read_text())['progress_sync']['username']==profile['username']
(ART/'runtime-receipt.json').write_text(json.dumps(RECEIPT,indent=2,ensure_ascii=False))
print(json.dumps({'cases':len(RECEIPT['cases']),'binary_sha256':BINARY}))
