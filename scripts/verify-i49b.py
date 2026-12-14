#!/usr/bin/env python3
"""I4.9.B final desktop scenarios; shared sim helper, isolated synthetic state."""
import json,hashlib,subprocess,shutil
from pathlib import Path
import sim
OUT=sim.out_dir('verso-i49b',clean=True,root='/private/tmp')
LIB=sim.books(OUT/'Library','selection.epub')
ART=sim.ROOT.parent/'Verso Reader Redesign'/'artifacts'/'i49b';ART.mkdir(parents=True,exist_ok=True)
CANARY='synthetic-runtime-old:fx'
report={'source':subprocess.check_output(['git','-C',str(sim.ROOT),'rev-parse','HEAD'],text=True).strip(),'binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'provenance':'Production desktop binary with isolated storage and synthetic credentials; simulated platform only. No real provider calls, physical/FAT/confidential Transfer acceptance.','cases':[]}
def state(name,extra=None):
 return sim.state(OUT/('state-'+name),LIB,{'setup_done':True,'koreader_progress':False,'check_updates':False,'translate_provider':'deepl','deepl_api_key':CANARY,**(extra or {})})
def tap(rect):
 if isinstance(rect,dict):rect=[rect[k]for k in ('x','y','w','h')]
 x,y,w,h=rect;return ['--tap',f'{x+w//2},{y+h//2}']
def run(name,st,steps=(),screen='settings/translate',keep=False):
 assert hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()==report['binary_sha256']
 png=OUT/(name+'.png');sim.run(png,[*steps,'--settle'],st,LIB,size=((1080,1440),300),screen=screen,log=OUT/(name+'.log'))
 result=json.loads(png.with_suffix('.state.json').read_text())
 text=json.dumps(result,ensure_ascii=False);assert CANARY not in text and 'synthetic-runtime-new' not in text
 report['cases'].append({'name':name,'state':result})
 if keep:shutil.copyfile(png,ART/(name+'.png'))
 return result
def row(r,name):return next(x for x in r['rows']if x['id']==name)
for wide in [False,True]:
 suffix='-wide'if wide else'';settings={'orientation':'landscape'if wide else'portrait'}
 st=state('translation'+suffix,settings);r=run('native-translation-http-guidance'+suffix,st,keep=not wide)
 assert r['overlay']['has_key']is True and r['overlay']['tier']=='free'
 google=tap(row(r,'provider')['rect'])+['--settle'] # shared picker opens separately
 opened=run('native-provider-picker'+suffix,st,google)
 assert opened['picker'] is not None
 # Native key replacement draft is blank in capture and masked visually.
 key=tap(r['overlay']['key_action']);draft=run('native-obscured-replacement'+suffix,st,key+['--text','synthetic-runtime-new'])
 assert draft['overlay']['editing']is True
 sleep=run('native-sleep-clears-draft'+suffix,st,key+['--text','synthetic-runtime-new','--sleep'])
 assert json.loads((st/'settings.json').read_text())['deepl_api_key']==CANARY
 # Default/saved Sync profile uses existing Server destination, atomic Save and gate guidance.
 st=state('sync'+suffix,{**settings,'progress_sync':{'on':False,'preset':'other','address':'https://synthetic.invalid/root','username':'synthetic-reader','key':'synthetic-derived-key'}})
 server=run('native-sync-profile-save'+suffix,st,screen='settings/sync-server',keep=True)
 assert any(x['id']=='save_profile'for x in server['rows']);assert all(x['id']!='test'for x in server['rows'])
 assert (st/'sync-state.json').exists()is False
 # Save with unchanged identity is durable but creates no Sync service/queue work.
 if any(x['id']=='save_profile'for x in server['rows']):
  saved=run('native-sync-storage-only-save'+suffix,st,tap(row(server,'save_profile')['rect']),screen='settings/sync-server')
  assert json.loads((st/'settings.json').read_text())['progress_sync']['key']=='synthetic-derived-key'
  assert not (st/'sync-state.json').exists()
 # Native retry owner: an ordinary settings temporary directory blocks write before rename.
 st=state('failed'+suffix,settings);base=run('native-replacement-baseline'+suffix,st)
 (st/'settings.json.tmp').mkdir()
 failed=run('native-replacement-failed-save'+suffix,st,tap(base['overlay']['key_action'])+['--text','synthetic-runtime-new','--edit','submit'],keep=not wide)
 assert failed['overlay']['editing']is True and failed['overlay']['has_key']is True
 assert json.loads((st/'settings.json').read_text())['deepl_api_key']==CANARY
 (st/'settings.json.tmp').rmdir()
 retried=run('native-replacement-retry'+suffix,st,tap(base['overlay']['key_action'])+['--text','synthetic-runtime-new','--edit','submit'])
 assert retried['overlay']['editing']is False and retried['overlay']['tier']=='pro'
 assert json.loads((st/'settings.json').read_text())['deepl_api_key']=='synthetic-runtime-new'
# No retained screenshot contains entered cleartext credential; only obscured drafts.
(ART/'runtime-receipt.json').write_text(json.dumps(report,indent=2,ensure_ascii=False))
print(json.dumps({'cases':len(report['cases']),'source':report['source'],'binary_sha256':report['binary_sha256']}))
