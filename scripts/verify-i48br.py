#!/usr/bin/env python3
"""B-R01–B-R06 through production dispatch, isolated Store and shared original fixtures."""
from pathlib import Path
import hashlib, json, shutil, subprocess, time
import sim
OUT=sim.out_dir('verso-i48br',clean=True,root='/private/tmp')
LIB=sim.books(OUT/'Library','selection.epub','text.pdf')
BASE=sim.state(OUT/'base',LIB)
REPORT={'batch':'I4.8.B final combined refinement','source':subprocess.check_output(['git','-C',str(sim.ROOT),'rev-parse','HEAD'],text=True).strip(),'binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'cases':[]}
KEEP={'font','keyboard','fit-picker','fit-picker-wide','71A','71B'}
def run(name,steps=(),state=BASE,wide=False,screen='settings/text-files',env=None):
 p=OUT/(name+'.png');sim.run(p,[*steps,'--settle'],state,LIB,size=((1648,1236),300)if wide else((1236,1648),300),screen=screen,env=env,log=OUT/(name+'.log'))
 r=json.loads(p.with_suffix('.state.json').read_text());REPORT['cases'].append({'name':name,'state':r})
 if name not in KEEP:p.unlink(missing_ok=True)
 (OUT/'verification.json').write_text(json.dumps(REPORT,indent=2));return r

def tap(r):
 return ['--tap',f"{r['x']+r['w']//2},{r['y']+r['h']//2}"]
def row(r,id):return next(x for x in r['rows']if x.get('id')==id)['rect']
def labelled(r,label):return next(x for x in r['rows']if x['label']==label)['rect']
def clone(name,settings=None):
 p=OUT/('state-'+name);shutil.copytree(BASE,p)
 if settings:
  raw=json.loads((p/'settings.json').read_text());raw.update(settings);(p/'settings.json').write_text(json.dumps(raw))
 return p

def raw(st):return json.loads((st/'settings.json').read_text())
def swipe(wide):return ['--swipe','1400,700,300,700']if wide else['--swipe','1000,1200,200,1200']
for wide in [False,True]:
 suffix='-wide'if wide else''
 # Actual installed inventory and stable guidance; native save and Inter recovery.
 r=run('font'+suffix,wide=wide,screen='settings/interface-font')
 assert r['fonts'][0]=='Inter'and'Publisher font'not in r['fonts']
 assert any('Book typography stays in the Reader.'in x['label']for x in r['rows'])
 st=clone('font'+suffix);candidate=next((x for x in r['rows']if x['label']in r['fonts']and x['label']!='Inter'),None)
 if candidate:
  run('font-selected'+suffix,tap(candidate['rect']),state=st,wide=wide,screen='settings/interface-font')
  assert raw(st)['ui_font']['name']==candidate['label']
  current=run('font-intent'+suffix,state=st,wide=wide,screen='settings/interface-font')
  assert any('Book typography stays in the Reader.'in x['label']for x in current['rows'])
  run('font-inter'+suffix,tap(labelled(current,'Inter (default)')),state=st,wide=wide,screen='settings/interface-font');assert raw(st).get('ui_font')is None
 fallback=clone('fallback'+suffix,{'ui_font':{'name':'Missing installed font','file':'/nonexistent/refinement-font.ttf'}})
 current=run('font-fallback'+suffix,state=fallback,wide=wide,screen='settings/interface-font');assert current['selected']['name']=='Missing installed font'and current['recovery']
 assert raw(fallback)['ui_font']['file']=='/nonexistent/refinement-font.ttf'
 # Last enabled stays on; enabling another restores normal control behavior.
 st=clone('keyboard'+suffix);r=run('keyboard'+suffix,state=st,wide=wide,screen='settings/keyboard-layouts')
 run('keyboard-locked'+suffix,tap(row(r,'en')),state=st,wide=wide,screen='settings/keyboard-layouts');assert raw(st).get('keyboard_layouts',['en'])==['en']
 run('keyboard-two'+suffix,tap(row(r,'de')),state=st,wide=wide,screen='settings/keyboard-layouts');assert raw(st)['keyboard_layouts']==['en','de']
 run('keyboard-one'+suffix,tap(row(r,'en')),state=st,wide=wide,screen='settings/keyboard-layouts');assert raw(st)['keyboard_layouts']==['de']
 # Same shared picker, independent stored leaves, complete rows and outside dismissal.
 st=clone('fit'+suffix,{'sleep_show':'cover_while_reading'});owner=run('sleep'+suffix,state=st,wide=wide,screen='settings/sleep-screen')
 for id,index,key,want in [('cover_fit',1,'sleep_cover_fit','fill'),('fit',0,'sleep_fit','fit')]:
  steps=[];r=owner
  if not any(x['id']==id for x in r['rows']):
   steps=swipe(wide);r=run('sleep-next-'+id+suffix,steps,state=st,wide=wide,screen='settings/sleep-screen')
  open_steps=steps+tap(row(r,id));p=run(('fit-picker'+suffix)if id=='cover_fit'else('picture-picker'+suffix),open_steps,state=st,wide=wide,screen='settings/sleep-screen')
  assert [x['label']for x in p['picker']['options']]==['Fit','Fill']
  assert all(x['rect']['h']>=round(79*1236/360)for x in p['picker']['options'])
  run('fit-choice-'+id+suffix,open_steps+tap(p['picker']['options'][index]['rect']),state=st,wide=wide,screen='settings/sleep-screen');assert raw(st)[key]==want
  closed=run('fit-outside-'+id+suffix,open_steps+['--tap','20,20'],state=st,wide=wide,screen='settings/sleep-screen');assert closed['picker']is None
 assert raw(st)['sleep_cover_fit']=='fill'and raw(st)['sleep_fit']=='fit'
 # Bottom-anchored compact footer, draft/save/back and numeric validity.
 st=clone('txt'+suffix);r=run('71A'if not wide else'txt-wide',state=st,wide=wide)
 button=row(r,'save_rescan');scale=1236/360;bottom=1236 if wide else 1648
 assert button['w']<round((448 if wide else 328)*scale)and button['x']==round(16*scale)
 assert abs(button['y']+button['h']-(bottom-round(12*scale)))<=2
 steps=tap(row(r,'show'));draft=run('txt-draft'+suffix,steps,state=st,wide=wide);assert draft['overlay']['draft']['show']is False and raw(st).get('text_files',True)
 run('txt-save'+suffix,steps+tap(row(draft,'save_rescan')),state=st,wide=wide);assert raw(st)['text_files']is False
 r=run('txt-restart'+suffix,state=st,wide=wide);assert r['overlay']['saved']['show']is False
 st=clone('numeric'+suffix);r=run('txt-numeric-owner'+suffix,state=st,wide=wide);steps=tap(row(r,'min_size'))
 bad=run('txt-invalid'+suffix,steps+['--edit','clear','--text','100001','--edit','submit'],state=st,wide=wide);assert bad['overlay']['input_error']and bad['overlay']['editor']
 assert raw(st).get('text_files_min_kb',50)==50
 # Import fixture: actual original EPUB remains protected, fixed-format PDF imports.
 def md5(path):
  data=path.read_bytes();digest=hashlib.md5()
  for offset in [0]+[1024<<(2*i)for i in range(11)]:
   sample=data[offset:offset+1024]
   if not sample:break
   digest.update(sample)
  return digest.hexdigest()
 version=next(x.split()[-1]for x in (sim.ROOT/'third_party/crengine/crengine/src/lvtinydom.cpp').read_text().splitlines()if x.startswith('#define DOM_VERSION_CURRENT '))
 for book,position in [('selection.epub',"last_xpointer='/body[1]/DocFragment[1]/body[1]/p[5]/text()[1].6200'"),('text.pdf','last_page=2')]:
  path=LIB/book;source=LIB/(path.stem+'.sdr')/('metadata.'+path.suffix[1:]+'.lua');source.parent.mkdir(exist_ok=True)
  source.write_text(f"return {{{position},percent_finished=0.5,partial_md5_checksum='{md5(path)}',cre_dom_version={version}}}")
 k=OUT/('KOReader'+suffix);k.mkdir();(k/'history.lua').write_text('return {'+','.join(f"{{file='{LIB/book}',time={int(time.time())-100}}}"for book in ['selection.epub','text.pdf'])+'}')
 env={'VERSO_KOREADER':str(k)};st=clone('import'+suffix)
 r=run('71B'if wide else'import-portrait',state=st,wide=wide,screen='settings/progress-import',env=env)
 assert r['overlay']['checked']==2 and r['overlay']['ready']==1 and r['overlay']['attention']==1,r
 steps=[]
 while not any(x['id']=='import'for x in r['rows']):
  assert len(steps)<12;steps+=swipe(wide);r=run('import-consent'+suffix+str(len(steps)),steps,state=st,wide=wide,screen='settings/progress-import',env=env)
 assert next(x for x in r['rows']if x['id']=='import')['label']=='Import 1 book'
 assert row(r,'import')['w']<round(250*scale)
 result=run('import-written'+suffix,steps+tap(row(r,'import')),state=st,wide=wide,screen='settings/progress-import',env=env)
 assert result['overlay']['stage']=='done'and result['overlay']['imported']==1 and result['overlay']['skipped']==1,result
 states=list((st/'books').glob('*.json'));assert len(states)==1
 saved=json.loads(states[0].read_text());assert saved['position']=='pdf:1'and saved['last_opened']==0 and not saved['finished']
 before=states[0].read_bytes();r=run('import-repeat'+suffix,state=st,wide=wide,screen='settings/progress-import',env=env)
 assert r['overlay']['ready']==0 and r['overlay']['unchanged']==1 and r['overlay']['attention']==1
 assert states[0].read_bytes()==before
 source=LIB/'selection.sdr/metadata.epub.lua';source.write_text(source.read_text().replace('/body[1]/DocFragment[1]/body[1]/p[5]/text()[1].6200','/body/p[999999]'))
 r=run('import-nonexistent'+suffix,state=st,wide=wide,screen='settings/progress-import',env=env);assert r['overlay']['ready']==0 and any('offline'in x['reason']for x in r['overlay']['reasons']);assert states[0].read_bytes()==before
REPORT['passed']=len(REPORT['cases']);(OUT/'verification.json').write_text(json.dumps(REPORT,indent=2));print(f"PASS: {REPORT['passed']} final-binary scenarios; {REPORT['binary_sha256']}")
