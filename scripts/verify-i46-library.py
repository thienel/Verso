#!/usr/bin/env python3
"""I4.6.C production Library fixtures and structured geometry/behavior receipts.
Uses the shared simulator and real EPUBs; isolated state, no source-book edits.
"""
import hashlib
import json
import shutil
from pathlib import Path
import sim

OUT=sim.out_dir('verso-i46-library',clean=True,root=sim.work_dir())
LIB=OUT/'Library';LIB.mkdir()
sources=sorted((sim.ROOT.parent/'epub').glob('*.epub'))
assert len(sources)>=12
for n,p in enumerate(sources[:20]):shutil.copy2(p,LIB/p.name)
for n in range(9):
    folder=LIB/f'Collection {n+1:02}';folder.mkdir()
    for p in sources[n:n+3]:shutil.copy2(p,folder/p.name)
for n in range(16):
    folder=LIB/f'Empty {n+1:02}';folder.mkdir();(folder/'unsupported.bin').write_text('not a supported book')
STATE=sim.state(OUT/'state',settings={'setup_complete':True,'show_empty_folders':True})
report={'batch':'I4.6.C','binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'cases':[]}
S=1236/360
KEEP={'hybrid-main-page2','hybrid-portrait','hybrid-landscape','browse-books','browse-genres','browse-picker','sort-view-landscape','list-portrait','search-keyboard','search-list-landscape','search-tiles-keyboard','home-dock'}

def at(x,y):return f'{round(x*S)},{round(y*S)}'
def tap(r):return sim.tap((r[0]+r[2]//2,r[1]+r[3]//2))
def run(name,steps=(),wide=False):
    png=OUT/(name+'.png');sim.run(png,[*steps,'--settle'],STATE,LIB,size=((1648,1236),300) if wide else ((1236,1648),300),log=OUT/(name+'.log'))
    result=json.loads(png.with_suffix('.state.json').read_text());report['cases'].append({'name':name,'state':result})
    if name not in KEEP:png.unlink(missing_ok=True)
    return result

def navigation(mode='folders',**kw):
    (STATE/'library-navigation.json').write_text(json.dumps({'browse':mode,**kw}))
def enter():return ['--settle','--tap',at(216,457)]
def swipe(body):
    x,y,w,h=body;return ['--swipe',f'{x+w*3//4},{y+h//2},{x+w//4},{y+h//2}']
run('scan')
home=run('home-dock');assert home['home']['pages'] in [2,3]
assert abs(home['home']['dots'][0]+home['home']['dots'][2]-round(345*S))<=1
navigation(folder=str(LIB))
base=run('hybrid-portrait',enter())
assert base['library']['empty']['count']==16,base
assert base['library']['capacity']==8,base
assert len(base['library']['visible'])==8
assert any(v['count'] for v in base['library']['visible'])
main=run('hybrid-main-page2',enter()+swipe(base['library']['body']))
assert main['library']['page']==2 and main['library']['empty']['page']==1
shelf=run('hybrid-empty-page2',enter()+swipe(base['library']['empty']['body']))
assert shelf['library']['page']==1 and shelf['library']['empty']['page']==2
navigation(folder=str(LIB))
wide=run('hybrid-landscape',['--settle','--tap',at(451,202)],wide=True)
assert wide['library']['capacity']==8 and len(wide['library']['empty']['visible'])==5,wide
for r in (base,wide):
    l=r['library'];assert l['fit_error'] is None
    for v in l['visible']:assert v['cell'][1]+v['cell'][3]<=round((359 if r['viewport'][0]>r['viewport'][1] else 435)*S)+2
for mode,label in [('books','All books'),('authors','Authors'),('series','Series'),('genres','Genres'),('status','Status')]:
    navigation(mode)
    r=run('browse-'+mode,enter())
    assert r['library']['browse']==label,r
    assert r['library']['empty']['count']==0
    if mode=='books':assert all(v['id'] for v in r['library']['visible'])
    navigation(mode)
    land_mode=run('browse-'+mode+'-landscape',['--settle','--tap',at(451,202)],wide=True)
    assert land_mode['library']['browse']==label and land_mode['library']['empty']['count']==0
navigation(folder=str(LIB))
run('browse-picker',enter()+['--tap',at(70,69)])
run('sort-view-landscape',['--settle','--tap',at(451,202),'--tap',at(357,69)],wide=True)
settings=json.loads((STATE/'settings.json').read_text());settings['library_view']='list';(STATE/'settings.json').write_text(json.dumps(settings))
navigation(folder=str(LIB))
listing=run('list-portrait',enter()+swipe(base['library']['body']));assert listing['library']['capacity']==5
search=run('search-keyboard',enter()+['--tap',at(200,23)])
assert search['library']['search']['keyboard']
keyboard=search['library']['search']['keyboard_rect'][1]
assert all(v['cell'][1]+v['cell'][3]<=keyboard for v in search['library']['visible'])
# Keyboard dismissal retains Search; the second Close restores the caller.
closed_keyboard=run('search-dismiss-keyboard',enter()+['--tap',at(200,23),'--tap',at(235,74)])
assert closed_keyboard['library']['search'] is not None and not closed_keyboard['library']['search']['keyboard']
closed_search=run('search-close',enter()+['--tap',at(200,23),'--tap',at(235,74),'--tap',at(235,74)])
assert closed_search['library']['search'] is None and closed_search['library']['folder']==str(LIB)
land_search=run('search-list-landscape',['--settle','--tap',at(451,202),'--tap',at(320,23),'--tap',at(355,74)],wide=True)
assert land_search['library']['view']=='List' and land_search['library']['capacity']==8
for v in land_search['library']['visible']:assert v['cell'][1]+v['cell'][3]<=round(315*S)+2
settings['library_view']='tiles';(STATE/'settings.json').write_text(json.dumps(settings))
tiles_search=run('search-tiles-keyboard',enter()+['--tap',at(200,23),'--text','science'])
assert len(tiles_search['library']['visible'])==min(4,tiles_search['library']['search']['count'])
assert tiles_search['library']['search']['query']=='science' and tiles_search['library']['search']['applied']=='science'
assert all(abs(v['cover'][2]-round(64*S))<=1 and abs(v['cover'][3]-round(96*S))<=1 for v in tiles_search['library']['visible'])
assert all(v['cell'][1]+v['cell'][3]<=tiles_search['library']['search']['keyboard_rect'][1] for v in tiles_search['library']['visible'])
settings['library_view']='list';(STATE/'settings.json').write_text(json.dumps(settings))
navigation(folder=str(LIB))
no_match=run('search-no-match',enter()+['--tap',at(200,23),'--text','zzzz-i46c-no-match'])
assert no_match['library']['search']['count']==0 and not no_match['library']['search']['pending']
clear=run('search-clear',enter()+['--tap',at(200,23),'--text','zzzz-i46c-no-match','--tap',at(197,74),'--tap',at(197,74)])
assert clear['library']['search']['query']=='' and clear['library']['search']['count']>0
submitted=run('search-submit',enter()+['--tap',at(200,23),'--text','science','--edit','submit'])
assert submitted['library']['search']['query']=='science' and not submitted['library']['search']['keyboard']
# A production nested folder and semantic Back restore the parent collection.
settings['library_view']='tiles';(STATE/'settings.json').write_text(json.dumps(settings))
first=base['library']['visible'][0]['cell']
nested=run('nested-folder',enter()+tap(first));assert nested['library']['folder']!=str(LIB)
parent=run('nested-parent',enter()+tap(first)+['--tap',at(37,69)]);assert parent['library']['folder']==str(LIB)
navigation(folder=str(LIB))
empty_folder=run('empty-folder',enter()+tap(base['library']['empty']['visible'][0]['cell']))
assert not empty_folder['library']['visible'] and empty_folder['library']['empty']['count']==0
assert (Path(empty_folder['library']['folder'])/'unsupported.bin').is_file()
nested_steps=enter()+tap(first)+['--tap',at(200,23)]
navigation(folder=str(LIB))
scoped=run('search-scoped-folder',nested_steps)
assert scoped['library']['search']['scope'].startswith('Collection') and scoped['library']['search']['count']==3
navigation(folder=str(LIB))
all_scope=run('search-switch-all',nested_steps+['--tap',at(151,119),'--tap',at(151,119)])
assert all_scope['library']['search']['scope']=='All' and all_scope['library']['search']['count']>3
assert all_scope['library']['folder']==scoped['library']['folder']
navigation(folder=str(LIB))
closed_nested=run('search-nested-close',nested_steps+['--tap',at(235,74),'--tap',at(235,74)])
assert closed_nested['library']['search'] is None and closed_nested['library']['folder']==scoped['library']['folder']
navigation(folder=str(LIB))
# Actual known counters open the shared expanded bar, outside tap collapses.
expanded=run('main-expanded',enter()+tap(base['library']['pager']))
assert expanded['library']['expanded'][2]>0
shelf_expanded=run('empty-expanded',enter()+tap(base['library']['empty']['pager']))
assert shelf_expanded['library']['empty']['page']==1 and shelf_expanded['library']['page']==1
settings['library_view']='list';settings['show_empty_folders']=False;(STATE/'settings.json').write_text(json.dumps(settings))
hidden=run('shelf-hidden',enter());assert hidden['library']['empty']['body']==[0,0,0,0]
assert hidden['library']['capacity']==6
(OUT/'evidence.json').write_text(json.dumps(report,indent=2))
print(f'PASS: {len(report["cases"])} fresh production cases; {OUT}')
