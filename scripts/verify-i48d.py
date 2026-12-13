#!/usr/bin/env python3
"""I4.8.D isolated production owners and structured receipts.
Synthetic credentials and disposable StarDict files only. Catalog tests use the
real pack metadata signed with a throwaway key at a deterministic loopback boundary;
archive integrity refusal is expected, never a successful online installation.
"""
from pathlib import Path
import hashlib, json, shutil, subprocess
import sim
OUT=sim.out_dir('verso-i48d',clean=True,root='/private/tmp')
LIB=sim.books(OUT/'Library','selection.epub')
NAMES=['Webster’s Unabridged Dictionary of the English Language','The Century Dictionary and Cyclopedia with Supplement','WordNet English Thesaurus']
BASE=sim.state(OUT/'base',LIB,{'drawer_tiles':['dark_mode','orientation','connections','refresh'],'auto_rotate':'all','koreader_progress':False,'translate_language':'de'})
for name in NAMES:sim.dictionary(BASE,name,[('leviathan','An immense sea creature.'),('word','A complete original dictionary definition. '*50)])
prefs=[{'id':n+'/test.ifo','disabled':False}for n in NAMES]
(BASE/'dictionaries.json').write_text(json.dumps({'future':{'kept':37},'sets':[{'id':'default','name':'Default','languages':[],'dictionaries':prefs},{'id':'english','name':'English','languages':['en'],'dictionaries':[{**p,'disabled':i==2}for i,p in enumerate(prefs)]}]}))
REPORT={'batch':'I4.8.D','source':subprocess.check_output(['git','-C',str(sim.ROOT),'rev-parse','HEAD'],text=True).strip(),'binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'boundary':'Local production owners; synthetic credentials/disposable files; deterministic signed loopback catalog, no real online/device acceptance.','cases':[]}
KEEP={'sets','set-wide','set-long','installed','catalog','pack','placement-picker','google-empty','deepl-saved','system','updates','downloads','save-failure'}
def clone(name,settings=None):
 p=OUT/('state-'+name);shutil.copytree(BASE,p)
 if settings:
  value=json.loads((p/'settings.json').read_text());value.update(settings);(p/'settings.json').write_text(json.dumps(value))
 return p
def tap(r):
 if isinstance(r,dict):r=[r[k]for k in ['x','y','w','h']]
 x,y,w,h=r;return ['--tap',f'{x+w//2},{y+h//2}']
def row(r,id):return next(x['rect']for x in r['rows']if x.get('id')==id or x.get('label')==id)
def tool(r,label):return next(x['rect']for x in r['toolbar']if x['label']==label)
def run(name,steps=(),state=BASE,screen='settings/dictionaries',env=None,checkpoints=None,device=None):
 png=OUT/(name+'.png');sim.run(png,[*steps,'--settle'],state,LIB,size=((1080,1440),300),screen=screen,env=env,checkpoints=checkpoints,device=device,log=OUT/(name+'.log'))
 r=json.loads(png.with_suffix('.state.json').read_text());REPORT['cases'].append({'name':name,'state':r})
 if name not in KEEP:png.unlink(missing_ok=True)
 (OUT/'verification.json').write_text(json.dumps(REPORT,indent=2));return r
def raw(p,file='settings.json'):return json.loads((p/file).read_text())
# Shared category has direct authoritative owners, with no extra index.
category=run('category');assert all(any(x['id']==id for x in category['rows'])for id in ['dictionaries','get_dictionaries','word_forms','lookup_position','translate'])
OPEN=tap(row(category,'dictionaries'));root=run('sets',OPEN);assert root['view']=='sets' and not root['pending']
custom=OPEN+tap(row(root,'English'));s=run('set-long',custom);assert s['view']=='set' and s['entries'] and not s['fit_error']
assert all(e['rect']['h']>=264 and e['toggle']['w']==132 and e['toggle']['h']==132 for e in s['entries'])
# Full measured dictionary rows paginate intact; independent controls persist.
st=clone('flags');r=run('flags',custom+tap(s['entries'][0]['toggle']),st)
assert raw(st,'dictionaries.json')['sets'][1]['dictionaries'][1]['id']==prefs[0]['id']
assert raw(st,'dictionaries.json')['sets'][0]['dictionaries']==prefs
assert raw(st,'dictionaries.json')['future']=={'kept':37}
st=clone('landscape',{'orientation':'landscape'});widecat=run('wide-category',state=st);wideopen=tap(row(widecat,'dictionaries'));wr=run('wide-root',wideopen,st);wsteps=wideopen+tap(row(wr,'English'));ws=run('set-wide',wsteps,st);assert not ws['fit_error']
assert all(e['rect']['h']>=168 and e['toggle']['w']==132 and e['toggle']['h']==132 for e in ws['entries'])
rot=run('set-rotation',custom+['--turn','landscape'],clone('rotate'),device='oasis3');assert rot['view']=='set' and not rot['fit_error']
# Default restriction is expressed by actual actions, with no language/delete control.
d=run('default',OPEN+tap(row(root,'Default')));assert [x['label']for x in d['toolbar']]==['Rename']
# Resources is an inventory, separate from set enablement.
inventory_steps=OPEN+tap(row(root,'Installed dictionaries'));inv=run('installed',inventory_steps);assert inv['view']=='installed' and not inv['entries']
forms=run('word-forms',tap(row(category,'word_forms')));assert forms['view']=='word_forms'
back=run('forms-caller',tap(row(category,'word_forms'))+['--tap','996,66']);assert back['id']=='dictionaries'
# Legacy false/true preference with shared two-choice picker, no new schema.
st=clone('placement');p=run('placement',state=st,screen='settings/dictionaries');assert next(x['value']for x in p['rows']if x['id']=='lookup_position')=='Fixed'
pp=run('placement-picker',tap(row(p,'lookup_position')),st,'settings/dictionaries');assert [x['label']for x in pp['picker']['options']]==['Adaptive','Fixed']
run('placement-save',tap(row(p,'lookup_position'))+tap(pp['picker']['options'][0]['rect']),st,'settings/dictionaries');assert raw(st)['dictionary_at_bottom'] is False and 'lookup_position'not in raw(st)
# Four provider/presence combinations, no actual/suffix key in receipts.
for provider,key,name in [('google',None,'google-empty'),('google','synthetic-saved:fx','google-retained'),('deepl',None,'deepl-empty'),('deepl','synthetic-saved:fx','deepl-saved')]:
 st=clone(name,{'translate_provider':provider,'deepl_api_key':key,'orientation':'landscape'if name=='deepl-saved'else'portrait'})
 r=run(name,state=st,screen='settings/translate');assert r['overlay']['provider']==provider and r['overlay']['has_key']==bool(key)
 if name=='deepl-saved':assert r['pages']==1 and any(x['id']=='key_status'for x in r['rows'])
 assert 'synthetic'not in json.dumps(r) and 'saved:fx'not in json.dumps(r)
# Durable preference failure uses actual atomic obstruction, preserving prior values.
st=clone('failure');p=run('failure-page',state=st,screen='settings/dictionaries');before=(st/'settings.json').read_bytes();marker=OUT/'obstruct'
def obstruct(_):(st/'settings.json.tmp').mkdir()
run('save-failure',['--checkpoint',str(marker)]+tap(row(p,'lookup_position'))+tap(pp['picker']['options'][0]['rect']),st,'settings/dictionaries',checkpoints={marker:obstruct})
assert(st/'settings.json').read_bytes()==before;(st/'settings.json.tmp').rmdir()
# System shell and source-derived version/check identity; no fabricated rollback.
st=clone('system');h=run('system',state=st,screen='settings/help');assert any(x['id']=='confirm_exit'for x in h['rows'])
assert not any(x['id']=='developer'for x in h['rows'])
run('exit-confirmation',tap(row(h,'confirm_exit')),st,'settings/help');assert raw(st)['confirm_exit'] is True
u=run('updates',state=st,screen='settings/updates');assert any(x['id']=='check'for x in u['rows']) and not any(x['id']=='go_back'for x in u['rows'])
dl=run('downloads',tap(row(h,'downloads')),st,'settings/help');assert dl['screen']=='downloads' and dl['modules']==[] # production fork intentionally has NETWORK_UPDATES=false
returned=run('downloads-return',tap(row(h,'downloads'))+['--tap','996,66'],st,'settings/help');assert returned['id']=='help'
# Settings from the retained Reader keeps actual anchor and returns through its drawer.
st=clone('reader');book=['--book',str(LIB/'selection.epub'),'--settle']
r=run('reader-origin',book,st,screen=None);anchor=r['presented']['position'];assert r['screen']=='Reader'
drawer_steps=book+['--swipe','540,10,540,800'];dr=run('reader-drawer',drawer_steps,st,screen=None)
settings_steps=drawer_steps+tap(dr['drawer']['settings']);sr=run('reader-settings',settings_steps,st,screen=None)
lookup_steps=settings_steps+tap(row(sr,'dictionaries'));lr=run('reader-lookup-preferences',lookup_steps,st,screen=None)
pick_steps=lookup_steps+tap(row(lr,'lookup_position'));picker=run('reader-placement-picker',pick_steps,st,screen=None)
changed=pick_steps+tap(picker['picker']['options'][0]['rect'])
rr=run('reader-restored',changed+['--tap','996,66','--tap','996,66','--tap','30,1380'],st,screen=None)
assert rr['screen']=='Reader' and rr['presented']['position']==anchor and not rr['drawer']
assert raw(st)['dictionary_at_bottom'] is False
# Actual local report completion (no upload), including saved-file existence.
st=clone('report');support=run('report-owner',state=st,screen='settings/help')
run('report-created',tap(row(support,'report')),st,'settings/help')
reports=list((st/'device/verso-redesign/reports').glob('report-*.txt'))
assert reports and all(p.is_file()for p in reports)
# Actual signed pack inventory through deterministic native catalog boundary.
folder=OUT/'catalog-boundary';folder.mkdir()
# Existing native fixture: three built packs, valid catalog signature, throwaway
# public key whose secret was deleted. No signing tool or trust bypass required.
for file in ['catalog.json','catalog.json.minisig','catalog.pub']:
 shutil.copy2(sim.ROOT/'crates/verso-update/testdata'/file,folder/file)
catalog=json.loads((folder/'catalog.json').read_text());key=folder/'catalog.pub';url=sim.serve_dictionaries(folder,catalog)
env={'VERSO_DICTIONARY_URL':url,'VERSO_DICTIONARY_KEY':str(key),'TMPDIR':'/private/tmp'}
st=clone('catalog');cat_steps=tap(row(category,'get_dictionaries'));c=run('catalog',cat_steps,st,env=env);assert c['cached'] and c['fresh'] and c['rows'] and not c['fit_error']
packrow=next(x for x in c['rows']if any(p['name']==x['label']for p in catalog['packs']))
pk=run('pack',cat_steps+tap(packrow['rect']),st,env=env);assert pk['details'] and pk['details']['destination'] in ['English','Default']
assert not pk['details']['fit_error']
REPORT['passed']=len(REPORT['cases']);(OUT/'verification.json').write_text(json.dumps(REPORT,indent=2));print(f"PASS: {REPORT['passed']} native scenarios; SHA256 {REPORT['binary_sha256']}")
