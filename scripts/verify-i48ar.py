#!/usr/bin/env python3
"""Focused final-refinement receipts through the production binary and native fixture.
The dispatcher unit matrix owns exhaustive boundaries; these cases exercise App/Books.
"""
from pathlib import Path
import hashlib,json,shutil,subprocess,sys
import sim
resume='--resume' in sys.argv
OUT=sim.out_dir('verso-i48ar',clean=not resume,root='/private/tmp')
LIB=Path('/private/tmp/verso-i48a/Library')
assert (LIB/'reader.epub').exists(),'Reuse original native fixture from I4.8.A receipts'
BASE=OUT/'base' if resume else sim.state(OUT/'base',LIB)
SHA=hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()
marker=OUT/'binary.sha256'
if resume:
 assert marker.exists()and marker.read_text().strip()==SHA,'Resume requires the same production binary'
else: marker.write_text(SHA+'\n')
REPORT={'batch':'I4.8.A final refinement','source':subprocess.check_output(['git','-C',str(sim.ROOT),'rev-parse','HEAD'],text=True).strip(),'binary_sha256':SHA,'cases':[]}
def run(name,steps=(),state=BASE,wide=False,screen=None,keep=False,device=None):
 existing=OUT/(name+'.state.json')
 if resume and existing.exists():
  result=json.loads(existing.read_text());REPORT['cases'].append({'name':name,'state':result});return result
 # Each replay starts from the same disposable book position; retain the saved
 # Settings and cache. Otherwise closing one replay becomes the next replay's origin.
 if '--book' in steps: shutil.rmtree(state/'books',ignore_errors=True)
 png=OUT/(name+'.png')
 sim.run(png,[*steps,'--settle'],state,LIB,size=((1648,1236),300) if wide else ((1236,1648),300),screen=screen,device=device,log=OUT/(name+'.log'))
 result=json.loads(png.with_suffix('.state.json').read_text());REPORT['cases'].append({'name':name,'state':result})
 if not keep:png.unlink(missing_ok=True)
 return result
def tap(r):
 if isinstance(r,dict):r=[r[k]for k in ['x','y','w','h']]
 return ['--tap',f'{r[0]+r[2]//2},{r[1]+r[3]//2}']
def row(r,id):return next(x for x in r['rows']if x['id']==id)['rect']
def point(x,y,wide=False):
 w,h=(1648,1236)if wide else(1236,1648)
 return ['--tap',f'{round(x*w)},{round(y*h)}']
def same(a,b):
 assert a['presented']==b['presented'],(a,b)
 assert not b.get('draft') and not b.get('unsaved') and b['search']['origin'] is None,b
for wide in [False,True]:
 suffix='landscape'if wide else'portrait'
 root=run('root-'+suffix,screen='settings',wide=wide,keep=True)
 controls=run('controls-'+suffix,screen='settings/tap-zones',wide=wide,keep=True,device='oasis3'if wide else None)
 picksteps=tap(row(controls,'zones'))
 picker=run('picker-'+suffix,picksteps,screen='settings/tap-zones',wide=wide,keep=True)
 options=picker['overlay']['tap_zones']['options'];assert len(options)==3
 assert (picker['overlay']['tap_zones']['panel'][2] < 1648) if wide else (picker['overlay']['tap_zones']['panel'][3] < 1648)
 for i,zones in enumerate(['standard','mirrored','halves']):
  for bookmark in [True,False]:
   state=OUT/f'state-{suffix}-{zones}-{bookmark}'
   if not state.exists(): shutil.copytree(BASE,state)
   raw=json.loads((state/'settings.json').read_text());raw.update({'bookmark_corner':bookmark,'future_setting':{'kept':7}});(state/'settings.json').write_text(json.dumps(raw))
   # Persist choice from the complete production Settings option target.
   chosen=run(f'chosen-{suffix}-{zones}-{bookmark}',picksteps+tap(options[i]['rect']),state=state,wide=wide,screen='settings/tap-zones')
   saved=json.loads((state/'settings.json').read_text());assert saved.get('tap_zones','standard')==zones and saved['bookmark_corner']==bookmark and saved['future_setting']=={'kept':7},saved
   book=['--book',str(LIB/'reader.epub'),'--settle']
   origin=run(f'origin-{suffix}-{zones}-{bookmark}',book,state=state,wide=wide)
   top=run(f'top-{suffix}-{zones}-{bookmark}',book+point(.5,.05,wide),state=state,wide=wide,keep=zones=='standard'and bookmark)
   assert top['drawer']and top['overlay']=='none',top
   same(origin,top)
   closed=run(f'top-dismiss-{suffix}-{zones}-{bookmark}',book+point(.5,.05,wide)+point(.05,.95,wide),state=state,wide=wide)
   assert not closed['drawer'];same(origin,closed)
   menu=run(f'menu-{suffix}-{zones}-{bookmark}',book+point(.5,.95,wide),state=state,wide=wide,keep=zones=='standard'and bookmark)
   assert menu['overlay']=='menu'and not menu['drawer'],menu
   same(origin,menu)
   dismissed=run(f'menu-dismiss-{suffix}-{zones}-{bookmark}',book+point(.5,.95,wide)+point(.5,.5,wide),state=state,wide=wide)
   assert dismissed['overlay']=='none';same(origin,dismissed)
   center=run(f'former-center-{suffix}-{zones}-{bookmark}',book+point(.5,.5,wide),state=state,wide=wide)
   assert center['overlay']=='none'and not center['drawer']and center['presented']['page']>origin['presented']['page'],center
 searchsteps=tap(root['search'])+['--text','page','--edit','submit']
 search=run('search-'+suffix,searchsteps,wide=wide,screen='settings',keep=True)
 home=next(x for x in search['results']if x['name']=='Home progress')
 opened=run('search-home-'+suffix,searchsteps+tap(home['rect']),wide=wide,screen='settings')
 assert opened['screen']=='Library & Home'and any(x['label']=='Home progress'for x in opened['controls']),opened
 # Root and child have native top-right navigation at reference44px header.
 close=point((458/480)if wide else(338/360),(22/360)if wide else(22/480),wide)
 back=run('search-back-'+suffix,searchsteps+tap(home['rect'])+close,wide=wide,screen='settings')
 assert back['query']=='page'and back['page']==search['page'],back
# Root Close restores the invoking production drawer, then the same Reader.
for wide in [False,True]:
 suffix='landscape'if wide else'portrait'
 state=OUT/f'state-{suffix}-standard-True'
 book=['--book',str(LIB/'reader.epub'),'--settle']
 top=json.loads((OUT/f'top-{suffix}-standard-True.state.json').read_text())
 settings=next(x['rect']for x in top['drawer']['tiles']if x['id']=='settings')
 enter=book+point(.5,.05,wide)+tap(settings)
 root=run('reader-settings-'+suffix,enter,state=state,wide=wide)
 assert root['screen']=='settings-root'and root['settings_drawer_origin'],root
 close=point((458/480)if wide else(338/360),(22/360)if wide else(22/480),wide)
 restored=run('reader-close-'+suffix,enter+close,state=state,wide=wide)
 assert restored['drawer']and not restored['settings_drawer_origin'],restored
 same(top,restored)
 dismissed=run('reader-close-dismiss-'+suffix,enter+close+point(.05,.95,wide),state=state,wide=wide)
 assert not dismissed['drawer'];same(top,dismissed)
 # Exercise the real accelerometer gate on its supported preset. The panel
 # is physically portrait; saved orientation determines the starting canvas.
 rotstate=OUT/('rotation-'+suffix)
 if not rotstate.exists(): sim.state(rotstate,LIB,{'auto_rotate':'all','orientation':'landscape'if wide else'portrait'})
 turned=not wide
 turn=book+['--turn','portrait'if wide else'landscape','--settle']
 origin=run('auto-rotated-origin-'+suffix,turn,state=rotstate,device='oasis3')
 assert origin['viewport']==([1236,1648]if wide else[1648,1236]),origin
 drawer=run('auto-rotated-top-'+suffix,turn+point(.5,.05,turned),state=rotstate,device='oasis3')
 assert drawer['drawer'];same(origin,drawer)
 menu=run('auto-rotated-menu-'+suffix,turn+point(.5,.95,turned),state=rotstate,device='oasis3')
 assert menu['overlay']=='menu';same(origin,menu)
# One actual horizontal swipe retains its existing App/Reader direction.
state=OUT/'state-portrait-standard-True'
book=['--book',str(LIB/'reader.epub'),'--settle']
origin=run('swipe-origin',book,state=state)
turned=run('swipe-next',book+['--swipe','1000,600,200,600'],state=state)
assert turned['presented']['page']>origin['presented']['page']and turned['overlay']=='none'
# Hardware keys keep the real App button owner on its supported device.
state=OUT/'state-landscape-standard-True'
book=['--book',str(LIB/'reader.epub'),'--settle']
origin=run('hardware-origin',book,state=state,wide=True,device='oasis3')
turned=run('hardware-next',book+['--key','next'],state=state,wide=True,device='oasis3')
assert turned['presented']['page']>origin['presented']['page']and turned['overlay']=='none'
# Home and Library share the incumbent caller restoration owner.
for library in [False,True]:
 suffix='library'if library else'home'
 home=run('caller-seed-'+suffix)
 before_steps=tap(home['navigation']['library'])if library else[]
 before=run('caller-'+suffix,before_steps)if library else home
 drawer_steps=before_steps+['--swipe','600,10,600,700']
 drawer=run('caller-drawer-'+suffix,drawer_steps)
 settings=next(x['rect']for x in drawer['drawer']['tiles']if x['id']=='settings')
 enter=drawer_steps+tap(settings)
 root=run('caller-settings-'+suffix,enter)
 assert root['screen']=='settings-root'and root['settings_drawer_origin'],root
 restored=run('caller-close-'+suffix,enter+point(338/360,22/480))
 assert restored['screen']==before['screen']and restored['drawer']and not restored['settings_drawer_origin'],restored
 if library: assert restored['library']['page']==before['library']['page']and restored['library']['browse']==before['library']['browse']
assert len({case['name']for case in REPORT['cases']})==len(REPORT['cases'])
assert SHA==hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()
(OUT/'evidence.json').write_text(json.dumps(REPORT,indent=2)+'\n')
print('PASS',len(REPORT['cases']),'production scenarios',OUT)
