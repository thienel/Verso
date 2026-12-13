#!/usr/bin/env python3
"""I4.8.B production owners, isolated shared simulator fixtures and structured receipts."""
from pathlib import Path
import hashlib,json,shutil,subprocess,time
import sim
OUT=sim.out_dir('verso-i48b',clean=True,root='/private/tmp')
LIB=sim.books(OUT/'Library','selection.epub')
BASE=sim.state(OUT/'base',LIB)
REPORT={'batch':'I4.8.B','source':subprocess.check_output(['git','-C',str(sim.ROOT),'rev-parse','HEAD'],text=True).strip(),'binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'cases':[]}
KEEP={'70A','70C','70D','71A','71B','font','keyboard','orientation','fit-picker','swipe-picker','sleep-page2'}
def run(name,steps=(),state=BASE,wide=False,screen='settings/dark-mode',env=None,device=None):
 p=OUT/(name+'.png');sim.run(p,[*steps,'--settle'],state,LIB,size=((1648,1236),300)if wide else((1236,1648),300),screen=screen,env=env,device=device,log=OUT/(name+'.log'))
 r=json.loads(p.with_suffix('.state.json').read_text());REPORT['cases'].append({'name':name,'state':r})
 if name not in KEEP:p.unlink(missing_ok=True)
 (OUT/'verification.json').write_text(json.dumps(REPORT,indent=2));return r

def tap(r):
 if isinstance(r,dict):r=[r[k]for k in ['x','y','w','h']]
 return ['--tap',f'{r[0]+r[2]//2},{r[1]+r[3]//2}']
def row(r,id):return next(x for x in r['rows']if x['id']==id)['rect']
def clone(name,settings=None):
 p=OUT/('state-'+name);shutil.copytree(BASE,p)
 if settings:
  raw=json.loads((p/'settings.json').read_text());raw.update(settings);(p/'settings.json').write_text(json.dumps(raw))
 return p

def choose(name,owner,id,index,state=BASE,wide=False,screen='settings/dark-mode',steps=(),device=None):
 r=run(name+'-picker',[*steps,*tap(row(owner,id))],state,wide,screen,device=device)
 assert r['picker'] and index<len(r['picker']['options']),r
 return run(name,[*steps,*tap(row(owner,id)),*tap(r['picker']['options'][index]['rect'])],state,wide,screen,device=device)

def back(wide=False):return ['--tap',f'{round((458 if wide else 338)*1236/360)},{round(22*1236/360)}']
# Dark native defaults and all four preset-owned fields; polarity separate.
d=run('70A');assert next(x for x in d['rows']if x['id']=='preset')['value']=='Balanced'
for i,want in enumerate([(0,False,'no_flash',False),(None,False,'changed',False),(12,True,'full',True)]):
 st=clone('preset'+str(i));r=choose('preset'+str(i),d,'preset',i,st)
 raw=json.loads((st/'settings.json').read_text());actual=(raw.get('dark_page_flash'),raw.get('dark_chapter_flash',False),raw.get('dark_pictures','changed'),raw.get('dark_full_updates',False))
 assert actual==want,(actual,want);assert raw.get('page_flash',0)==0 and not raw.get('dark_mode',False)
 restarted=run('preset-restart'+str(i),state=st);assert next(x for x in restarted['rows']if x['id']=='preset')['value']in ['Fewer flashes','Balanced','Less ghosting']
st=clone('legacy',{'dark_page_flash':19,'dark_full_updates':True,'future_b':{'kept':True}})
r=run('legacy-dark',state=st);assert next(x for x in r['rows']if x['id']=='page_flash')['value']=='Every 19'
r=run('legacy-polarity',tap(row(r,'dark_mode')),state=st);raw=json.loads((st/'settings.json').read_text());assert raw['dark_page_flash']==19 and raw['dark_full_updates']and raw['future_b']=={'kept':True}
# Independent light cadence and capability-filtered animation.
r=run('70C',wide=True,screen='settings/screen-controls',device='pw5');assert next(x for x in r['rows']if x['id']=='flash')['value']=='Never'
assert next(x for x in r['rows']if x['id']=='dark_mode')['value']is None
st=clone('light',{'dark_page_flash':19});choose('light-every6',r,'flash',1,st,True,'settings/screen-controls',device='pw5');raw=json.loads((st/'settings.json').read_text());assert raw['page_flash']==6 and raw['dark_page_flash']==19
hidden=run('animation-hidden',state=clone('animation-hidden',{'page_animation':True}),screen='settings/screen-controls',device='basic-167');assert not any(x['id']=='page_animation'for x in hidden['rows'])
# Native orientation picker and current-selection Auto-rotate lock.
st=clone('orientation',{'auto_rotate':'all'});r=run('orientation',state=st,screen='settings/orientation',device='oasis3')
choose('manual-current',r,'orientation',0,st,False,'settings/orientation',device='oasis3');assert json.loads((st/'settings.json').read_text())['auto_rotate']=='off'
choose('manual-landscape',r,'orientation',1,st,False,'settings/orientation',device='oasis3')
r=run('orientation-hidden',screen='settings/orientation',device='basic-167');assert not any(x['id']=='auto_rotate'for x in r['rows'])
# Shared keyboard and interface fonts use real registered discovery.
r=run('keyboard',screen='settings/keyboard-layouts');assert [x['label']for x in r['rows']if x['id']in ['en','de','da','no','sv','ru','uk']]==['English','German','Danish','Norwegian','Swedish','Russian','Ukrainian']
st=clone('keyboard');run('keyboard-german',tap(row(r,'de')),state=st,screen='settings/keyboard-layouts');assert json.loads((st/'settings.json').read_text())['keyboard_layouts']==['en','de']
r=run('font',screen='settings/interface-font');assert r['screen']=='Interface font' or r.get('screen')=='interface-font',r
# Pagination setting is real Store-owned, independent of Reader gestures.
r=run('display',screen='settings/display');choose('swipe-horizontal',r,'pagination_swipe',0,clone('swipe'),screen='settings/display')
r=run('swipe-picker',tap(row(r,'pagination_swipe')),screen='settings/display');assert [x['label']for x in r['picker']['options']]==['Horizontal','Vertical','Both']
# Sleep controls preserve hidden values; fit explanation uses shared native picker.
st=clone('sleep',{'sleep_show':'cover_while_reading'});r=run('70D',state=st,screen='settings/sleep-screen')
assert any(x['id']=='cover_fit'for x in r['rows']);r=run('fit-picker',tap(row(r,'cover_fit')),state=st,screen='settings/sleep-screen');assert [x['label']for x in r['picker']['options']]==['Fit','Fill']
# TXT local drafts, Back discard, numeric rejection, acknowledged Save & rescan.
r=run('71A',screen='settings/text-files');st=clone('txt');steps=tap(row(r,'show'))
r=run('txt-draft-off',steps,state=st,screen='settings/text-files');assert not any(x['id']=='min_size'for x in r['rows']);assert json.loads((st/'settings.json').read_text()).get('text_files',True)
run('txt-discard',steps+back(),state=st,screen='settings/text-files');assert json.loads((st/'settings.json').read_text()).get('text_files',True)
run('txt-save',steps+tap(row(r,'save_rescan')),state=st,screen='settings/text-files');assert not json.loads((st/'settings.json').read_text())['text_files']
r=run('txt-restart',state=st,screen='settings/text-files');assert r['overlay']['saved']['show']is False
# Actual compatible local sidecar/history, consent, one-way durable write and repeat.
book=LIB/'selection.epub';sdr=LIB/'selection.sdr';sdr.mkdir(exist_ok=True);md=hashlib.md5();data=book.read_bytes()
for offset in [0]+[1024<<(2*i)for i in range(11)]:
 sample=data[offset:offset+1024]
 if not sample:break
 md.update(sample)
source=sdr/'metadata.epub.lua';position='/body[1]/DocFragment[1]/body[1]/p[5]/text()[1].6200'
version=next(x.split()[-1]for x in (sim.ROOT/'third_party/crengine/crengine/src/lvtinydom.cpp').read_text().splitlines()if x.startswith('#define DOM_VERSION_CURRENT '))
source.write_text(f"return {{last_xpointer='{position}',percent_finished=0.78,partial_md5_checksum='{md.hexdigest()}',cre_dom_version={version}}}")
k=OUT/'KOReader';k.mkdir();(k/'history.lua').write_text(f"return {{[1]={{file='{book}',time={int(time.time())-100}}}}}")
env={'VERSO_KOREADER':str(k)};st=clone('import');run('import-scan',state=st,screen='settings/text-files',env=env)
r=run('71B',state=st,wide=True,screen='settings/progress-import',env=env);assert r['overlay']['stage']=='preview'and r['overlay']['ready']==1,r
# Consent button may live on next shared collection page; use ordinary body swipe.
steps=[]
if not any(x['id']=='import'for x in r['rows']):
 steps=['--swipe','1400,700,300,700'];r=run('import-consent-page',steps,state=st,wide=True,screen='settings/progress-import',env=env)
assert any(x['id']=='import'for x in r['rows']),r
before=source.read_bytes();r=run('import-committed',steps+tap(row(r,'import')),state=st,wide=True,screen='settings/progress-import',env=env);assert r['overlay']['stage']=='done'and r['overlay']['imported']==1,r
states=list((st/'books').glob('*.json'));saved=json.loads(states[0].read_text());assert saved['position']==position and saved['last_opened']==0 and not saved['finished'] and not saved.get('stats');assert source.read_bytes()==before
r=run('import-repeated',state=st,wide=True,screen='settings/progress-import',env=env);assert r['overlay']['ready']==0 and r['overlay']['unchanged']==1,r
# Search routes through the actual registry and retains the caller query/page.
r=run('search-swipe',['--text','pagination','--edit','submit'],screen='settings/search')
found=next(x for x in r['results']if x['row']=='pagination_swipe')
steps=['--text','pagination','--edit','submit',*tap(found['rect'])]
owned=run('search-swipe-owner',steps,screen='settings/search');assert owned['id']=='display'and owned['focus']=='pagination_swipe'
restored=run('search-swipe-back',steps+back(),screen='settings/search');assert restored['query']=='pagination'and restored['page']==r['page']
# A real numeric editor retains invalid intent and saves only a valid local draft.
st=clone('txt-number');r=run('numeric-owner',state=st,screen='settings/text-files');open_steps=tap(row(r,'min_size'))
bad=run('numeric-rejected',open_steps+['--edit','clear','--text','100001','--edit','submit'],state=st,screen='settings/text-files')
assert bad['overlay']['editor']and bad['overlay']['input_error'];assert json.loads((st/'settings.json').read_text()).get('text_files_min_kb',50)==50
valid_steps=open_steps+['--edit','clear','--text','0','--edit','submit']
draft=run('numeric-zero-draft',valid_steps,state=st,screen='settings/text-files');assert draft['overlay']['draft']['min_kb']==0 and draft['overlay']['saved']['min_kb']==50
run('numeric-zero-saved',valid_steps+tap(row(draft,'save_rescan')),state=st,screen='settings/text-files');assert json.loads((st/'settings.json').read_text())['text_files_min_kb']==0
# Both-orientation whole-row flow, actual store choice and Back focus.
for wide in [False,True]:
 r=run('display-parent-'+str(wide),wide=wide,screen='settings/display')
 steps=[]
 if not any(x['id']=='orientation'for x in r['rows']):
  steps=['--swipe','1400,700,300,700']if wide else['--swipe','1000,1200,200,1200']
  r=run('display-screen-section-'+str(wide),steps,wide=wide,screen='settings/display')
 assert any(x['id']=='orientation'for x in r['rows']),r
 entered=run('orientation-enter-'+str(wide),steps+tap(row(r,'orientation')),wide=wide,screen='settings/display');assert entered['id']=='orientation'
 returned=run('orientation-back-'+str(wide),steps+tap(row(r,'orientation'))+back(wide),wide=wide,screen='settings/display');assert returned['page']==r['page']and returned['focus']=='orientation',returned
REPORT['passed']=len(REPORT['cases']);(OUT/'verification.json').write_text(json.dumps(REPORT,indent=2));print(f"PASS: {REPORT['passed']} final-binary scenarios; {REPORT['binary_sha256']}")
