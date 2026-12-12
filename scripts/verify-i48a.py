#!/usr/bin/env python3
"""Centralized I4.8.A production receipts; original native fixture, isolated state.
Only representative Settings/Reading views retain PNGs; other states are JSON.
"""
from pathlib import Path
import hashlib,json,shutil,subprocess
import sim
OUT=sim.out_dir('verso-i48a',clean=True,root='/private/tmp')
LIB=OUT/'Library';LIB.mkdir();shutil.copyfile(sim.FIXTURES/'reader.epub',LIB/'reader.epub')
BASE=sim.state(OUT/'base',LIB)
SHA=hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()
REPORT={'batch':'I4.8.A','native_source':subprocess.check_output(['git','-C',str(sim.ROOT),'rev-parse','HEAD'],text=True).strip(),'canonical_baseline':'43f8c5b','binary_sha256':SHA,'cases':[]}
KEEP={'68A','68B','68C','68D','69A','69B','69C','search','tap-picker','shaping-picker'}
def run(name,steps=(),state=BASE,wide=False,screen=None,checkpoints=None,env=None,device=None):
 png=OUT/(name+'.png')
 sim.run(png,[*steps,'--settle'],state,LIB,size=((1648,1236),300)if wide else((1236,1648),300),screen=screen,checkpoints=checkpoints,env=env,device=device,log=OUT/(name+'.log'))
 result=json.loads(png.with_suffix('.state.json').read_text());REPORT['cases'].append({'name':name,'state':result})
 if name not in KEEP:png.unlink(missing_ok=True)
 return result

def tap(r):
 if isinstance(r,dict):r=[r[k]for k in ['x','y','w','h']]
 return ['--tap',f'{r[0]+r[2]//2},{r[1]+r[3]//2}']
def row(r,id):return next(x for x in r['rows']if x['id']==id)['rect']
def logical(x,y):return ['--tap',f'{round(x*1236/360)},{round(y*1236/360)}']
def clone(name):p=OUT/('state-'+name);shutil.copytree(BASE,p);return p
ROOTS=['Reading','Library & Home','Display & interface','Dictionaries & translation','Connections','System & support']
for wide in [False,True]:
 home=run('home-'+str(wide),wide=wide)
 swipe=['--swipe','600,10,600,700']
 drawer=run('home-drawer-'+str(wide),swipe,wide=wide)
 enter=swipe+tap(next(x['rect']for x in drawer['drawer']['tiles']if x['id']=='settings'))
 root=run('68B'if wide else'68A',enter,wide=wide)
 assert root['screen']=='settings-root'and[x['label']for x in root['rows']]==ROOTS,root
 close=logical(458 if wide else 338,22)
 restored=run('home-restored-'+str(wide),enter+close,wide=wide)
 assert restored['screen']==home['screen']and restored['drawer'],restored
 readingsteps=enter+tap(row(root,'reading'))
 reading=run('68D'if wide else'69A',readingsteps,wide=wide)
 assert reading['screen']=='settings-page'and reading['id']=='reading',reading
 assert not {'text','page_layout','rtl_page_turns'}&{x['id']for x in reading['rows']}
 # Parent rotation and complete-row page movement; whole groups retain their owner.
 rotated=run('reading-rotated-'+str(wide),readingsteps+['--turn','portrait'if wide else'landscape'],wide=wide)
 assert rotated['id']=='reading'
 controlssteps=readingsteps+tap(row(reading,'tap_zones'))
 controls=run('69B'if wide else'controls-portrait',controlssteps,wide=wide)
 assert controls['id']=='tap-zones',controls
 assert not {'swap','rtl_page_turns'}&{x['id']for x in controls['rows']}
 pickersteps=controlssteps+tap(row(controls,'zones'))
 picker=run('tap-picker'if wide else'tap-picker-portrait',pickersteps,wide=wide)
 assert len(picker['overlay']['tap_zones']['options'])==3,picker
 if wide:
  changed=run('zones-written',pickersteps+tap(picker['overlay']['tap_zones']['options'][1]['rect']),state=clone('zones'),wide=wide)
  assert json.loads((OUT/'state-zones/settings.json').read_text())['tap_zones']=='mirrored'
 back=run('controls-back-'+str(wide),controlssteps+close,wide=wide)
 assert back['id']=='reading'and back['focus']=='tap_zones',back
 # Search opens actual category owner and Back returns to retained results.
 searchsteps=enter+tap(root['search'])+['--text','page','--edit','submit']
 search=run('search'if not wide else'search-wide',searchsteps,wide=wide)
 assert search['screen']=='settings-search'and not search['keyboard'],search
 assert not any(x['page']in ['text','page-layout']for x in search['results']),search
 page_result=next(x for x in search['results']if x['row']=='page_numbers')
 selected=run('search-owned-'+str(wide),searchsteps+tap(page_result['rect']),wide=wide)
 assert selected['id']=='reading'and selected['focus']=='page_numbers',selected
 searchback=run('search-back-'+str(wide),searchsteps+tap(page_result['rect'])+close,wide=wide)
 assert searchback['query']=='page'and searchback['page']==search['page'],searchback
 if not wide:
  display=run('68C',enter+tap(row(root,'display')))
  assert display['id']=='display'
  highlightssteps=readingsteps+tap(row(reading,'highlights'))
  highlights=run('69C',highlightssteps)
  assert {x['id']for x in highlights['rows']}>= {'highlight','underline','strikethrough'}
  assert not any(x['id']=='color'for x in highlights['rows'])
  changed=run('highlight-written',highlightssteps+tap(row(highlights,'underline')),state=clone('highlight'))
  raw=json.loads((OUT/'state-highlight/settings.json').read_text());assert raw['highlight']['style']=='underline',raw
  pagepickersteps=readingsteps+tap(row(reading,'page_numbers'))
  pp=run('page-picker',pagepickersteps);assert pp['picker']['title']=='Page numbers'
  written=run('page-written',pagepickersteps+tap(pp['picker']['options'][1]['rect']),state=clone('pages'))
  assert json.loads((OUT/'state-pages/settings.json').read_text())['page_numbers']=='book'
# Production Library entry restores the exact view/page without a document origin.
home=run('library-origin-home');library_steps=tap(home['navigation']['library'])
library=run('library-origin',library_steps)
library_drawer=run('library-drawer',library_steps+['--swipe','600,10,600,700'])
library_settings=library_steps+['--swipe','600,10,600,700']+tap(next(x['rect']for x in library_drawer['drawer']['tiles']if x['id']=='settings'))
r=run('library-settings',library_settings);assert r['screen']=='settings-root'
restored=run('library-restored',library_settings+logical(338,22))
assert restored['library']['page']==library['library']['page'] and restored['library']['browse']==library['library']['browse']
# Reader entry uses its real existing drawer. Root Close restores that drawer,
# then dismissal reveals the same presented position and generation.
book=['--book',str(LIB/'reader.epub'),'--settle']
reader=run('reader-origin',book);assert reader['screen']=='Reader',reader
swipe=['--swipe','600,10,600,700']
drawer=run('reader-drawer',book+swipe);assert drawer['drawer'],drawer
settings_tile=next(x['rect']for x in drawer['drawer']['tiles']if x['id']=='settings')
reader_settings=book+swipe+tap(settings_tile)
r=run('reader-settings',reader_settings);assert r['screen']=='settings-root'and r['settings_drawer_origin'],r
back=run('reader-drawer-restored',reader_settings+logical(338,22));assert back['drawer']and not back['settings_drawer_origin'],back
back=run('reader-restored',reader_settings+logical(338,22)+logical(30,460))
assert back['screen']=='Reader'and not back['drawer']and back['presented']['position']==reader['presented']['position'],back
# A real pre-rename write failure reverts the immediate control and keeps raw data.
state=clone('write-failure');root=run('failure-root',screen='settings',state=state)
steps=tap(row(root,'reading'));reading=run('failure-reading',steps,state=state,screen='settings')
marker=OUT/'write-block'
def obstruct(_): (state/'settings.json.tmp').mkdir()
failed=run('failed-write',steps+['--checkpoint',str(marker)]+tap(row(reading,'koreader')),state=state,screen='settings',checkpoints={marker:obstruct})
assert failed['transient_notice']and "Couldn't save"in failed['transient_notice'],failed
assert json.loads((state/'settings.json').read_text()).get('koreader_progress',True) is True
(state/'settings.json.tmp').rmdir()
retried=run('write-retried',steps+tap(row(reading,'koreader')),state=state,screen='settings')
assert json.loads((state/'settings.json').read_text())['koreader_progress'] is False

# Real capability presets expose hardware/color controls without changing their owners.
hardware=run('69B',screen='settings/tap-zones',wide=True,device='oasis3')
assert any(x['id']=='swap'for x in hardware['rows']),hardware
colorstate=clone('color')
color=run('color-capability',state=colorstate,screen='settings/highlights',device='colorsoft')
assert any(x['id']=='color'for x in color['rows']),color
colorsteps=tap(row(color,'color'))
colorpicker=run('color-picker',colorsteps,state=colorstate,screen='settings/highlights',device='colorsoft')
assert len(colorpicker['picker']['options'])==5,colorpicker
run('color-written',colorsteps+tap(colorpicker['picker']['options'][2]['rect']),state=colorstate,screen='settings/highlights',device='colorsoft')
assert json.loads((colorstate/'settings.json').read_text())['highlight']['color']=='blue'
gray=run('gray-retains-color',state=colorstate,screen='settings/highlights')
assert not any(x['id']=='color'for x in gray['rows'])and json.loads((colorstate/'settings.json').read_text())['highlight']['color']=='blue'
# The value chosen in the production tap picker changes actual Reader page turns.
standard=run('standard-left',book+logical(20,240),state=clone('standard-reader'))
mirrored=run('mirrored-left',book+logical(20,240),state=OUT/'state-zones')
assert standard['presented']['page']==reader['presented']['page'] and mirrored['presented']['page']>standard['presented']['page'],(standard,mirrored)

# Reading controls are still native capability-gated on a device with hardware page buttons.
# Conditional Color paths and failed writes are checked with actual Store/native tests below.
assert SHA==hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()
(OUT/'evidence.json').write_text(json.dumps(REPORT,indent=2));print('PASS',len(REPORT['cases']),'production scenarios',OUT)
