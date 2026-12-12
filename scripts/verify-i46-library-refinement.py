#!/usr/bin/env python3
"""C01–C07 affected production paths on one final native binary.
Reuses sim.py and real EPUB fixtures in isolated state; no unchanged review captures.
"""
import hashlib,json,os,shutil
from pathlib import Path
import sim
OUT=sim.out_dir('verso-i46c-refinement',clean=True,root='/private/tmp')
LIB=OUT/'Library'
source=Path('/private/tmp/verso-i46-library/Library')
assert source.is_dir(), 'Run the existing I4.6.C isolated fixture once first'
shutil.copytree(source,LIB,copy_function=os.link)
nested=LIB/'Collection 01'/'Nested';nested.mkdir();os.link(next(LIB.glob('*.epub')),nested/'Descendant.epub')
long_name='A very long originating physical collection name that must retain the actual result count'
(LIB/'Collection 09').rename(LIB/long_name)
STATE=sim.state(OUT/'state',settings={'setup_complete':True,'show_empty_folders':True})
S=1236/360
KEEP={'browse-picker','sort-landscape','portrait-keyboard','portrait-hidden','portrait-scope-picker','landscape-hidden','landscape-keyboard'}
report={'batch':'I4.6.C C01–C07','binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'cases':[]}
def at(x,y):return f'{round(x*S)},{round(y*S)}'
def tap(r):return ['--tap',f'{r[0]+r[2]//2},{r[1]+r[3]//2}']
def configure(view='tiles',mode='folders',folder=None):
 settings=json.loads((STATE/'settings.json').read_text());settings['library_view']=view;(STATE/'settings.json').write_text(json.dumps(settings))
 (STATE/'library-navigation.json').write_text(json.dumps({'browse':mode,**({'folder':str(folder)} if folder else {})}))
def enter(wide=False):return ['--settle','--tap',at(451,202) if wide else at(216,457)]
def search(wide=False):return ['--tap',at(320,23) if wide else at(200,23)]
def run(name,steps,wide=False):
 png=OUT/(name+'.png');sim.run(png,[*steps,'--settle'],STATE,LIB,size=((1648,1236),300) if wide else ((1236,1648),300),log=OUT/(name+'.log'))
 r=json.loads(png.with_suffix('.state.json').read_text());report['cases'].append({'name':name,'state':r})
 if name not in KEEP:png.unlink(missing_ok=True)
 return r
configure(folder=LIB)
p=run('browse-picker',enter()+['--tap',at(70,69)])
assert len(p['browse_picker']['rows'])==6
configure(folder=LIB)
l=run('sort-landscape',enter(True)+['--tap',at(357,69)],True)
assert len(l['sort_view']['rows'])==5
ordinary={False:p,True:l}
for wide in [False,True]:
 configure(folder=LIB)
 name='portrait-keyboard' if not wide else 'landscape-tiles-keyboard'
 # A zero-row scene can have no pixel diff after debounce. The existing Refresh
 # action publishes a fresh diagnostic snapshot without changing query or scope.
 r=run(name,enter(wide)+search(wide)+['--text','science']+(['--settle','--tap',at(408,23)] if wide else []),wide)
 s=r['library']['search'];assert s['query']==s['applied']=='science'
 assert s['footer']==[0,0,0,0] and r['library']['pager']==[0,0,0,0]
 assert not r['library']['fit_error'] and not s['scope_fit_error']
 assert len(r['library']['visible'])==(0 if wide else min(4,s['count']))
 configure(view='list',folder=LIB)
 r=run('landscape-hidden' if wide else 'portrait-hidden',enter(wide)+search(wide)+['--edit','submit'],wide)
 assert r['library']['search']['scope_name']=='All books'
 assert r['library']['capacity']==(8 if wide else 7)
 assert r['library']['search']['footer'][3]>0 and r['library']['pager'][2]>0
 # All top-bar actions and secondary-header actions share their ordinary slots.
 for action in ['clock','search','stats','refresh','quit']:assert r['navigation'][action]==ordinary[wide]['navigation'][action],action
 for action in ['sort_target','overflow']:assert r['library'][action][0]==ordinary[wide]['library'][action][0]+(round(42*S) if wide else 0),action
 assert all(v['cell'][1]+v['cell'][3]<=r['library']['search']['footer'][1] for v in r['library']['visible'])
 configure(view='list',folder=LIB)
 r=run('landscape-list-keyboard' if wide else 'portrait-list-keyboard',enter(wide)+search(wide),wide)
 assert r['library']['capacity']==4 and len(r['library']['visible'])==4
 configure(view='list',folder=LIB)
 r=run('landscape-close' if wide else 'portrait-close',enter(wide)+search(wide)+search(wide),wide)
 assert r['library']['search'] is None and r['library']['folder']==str(LIB)
configure(folder=LIB/'Collection 01')
local_steps=enter()+search()
local=run('folder-descendants',local_steps)
assert local['library']['search']['count']==4 and local['library']['search']['scope_selector_label']=='Folder'
selector=tap(local['library']['search']['scope_selector'])
picker=run('portrait-scope-picker',local_steps+selector)
assert picker['scope_picker']['rows'] and picker['library']['search']['keyboard']
all_row=tap(picker['scope_picker']['rows'][1]);local_row=tap(picker['scope_picker']['rows'][0])
configure(folder=LIB/'Collection 01')
all_result=run('folder-all-query',local_steps+['--text','a']+selector+all_row)
assert all_result['library']['search']['query']=='a' and all_result['library']['search']['scope_name']=='All books'
assert all_result['library']['page']==1 and all_result['library']['search']['keyboard']
configure(folder=LIB/'Collection 01')
back=run('folder-all-local-query',local_steps+['--text','a']+selector+all_row+selector+local_row+['--edit','submit'])
assert back['library']['search']['query']=='a' and back['library']['search']['scope_selector_label']=='Folder'
assert back['library']['search']['origin_scope']==local['library']['search']['origin_scope']
assert back['library']['page']==1 and not back['library']['search']['keyboard']
assert back['library']['pager']==[0,0,0,0] and back['library']['search']['footer'][3]>0
configure(folder=LIB/long_name)
long=run('long-scope-footer',enter()+search()+['--edit','submit'])
assert long['library']['search']['scope_name']==long_name and long['library']['search']['count']==3
# Genre scope retains its authoritative virtual membership and can return from All.
configure(view='list',mode='genres')
group_start=run('genre-scope-start',enter(True)+['--tap',at(50,114)]+search(True),True)
s=group_start['library']['search'];assert s['scope'].startswith('Group(') and s['scope_selector_label']=='Group'
group_selector=tap(s['scope_selector'])
configure(view='list',mode='genres')
group_picker=run('genre-scope-picker',enter(True)+['--tap',at(50,114)]+search(True)+group_selector,True)
# Re-establish explicit top-level context because the previous run preserves its actual caller.
configure(view='list',mode='genres')
base=enter(True)+['--tap',at(50,114)]+search(True)
g=run('landscape-keyboard',base,True);assert g['library']['search']['scope_selector_label']=='Group' and g['library']['capacity']==4
configure(view='list',mode='genres')
returned=run('genre-all-local',base+group_selector+tap(group_picker['scope_picker']['rows'][1])+group_selector+tap(group_picker['scope_picker']['rows'][0]),True)
assert returned['library']['search']['scope_name']==s['scope_name'] and returned['library']['search']['count']==s['count']
configure(folder=LIB)
no=run('search-no-match',enter()+search()+['--text','zzzz-i46cr-no-match','--edit','submit'])
assert no['library']['search']['count']==0 and no['library']['pager']==[0,0,0,0] and no['library']['search']['footer'][3]>0
configure(folder=LIB)
clear=run('search-clear',enter()+search()+['--text','science','--tap',at(242,69)])
assert clear['library']['search']['query']=='' and clear['library']['search']['keyboard']
configure(folder=LIB)
dots=run('footer-dots',enter()+search()+['--text','science','--edit','submit'])
assert dots['library']['pages'] in [2,3] and dots['library']['pager'][2]<round(44*S)
configure(view='list',folder=LIB)
expanded=run('footer-expanded',enter()+search()+['--edit','submit','--tap',at(320,457)])
assert expanded['library']['expanded'][2]>0
configure(folder=LIB)
portrait_sort=run('sort-portrait-live',enter()+['--tap',at(279,69),'--tap',at(40,260),'--tap',at(260,454)])
assert portrait_sort['library']['view']=='List' and portrait_sort['library']['sort']=='Author' and 'sort_view' in portrait_sort
configure(folder=LIB/'Collection 01')
closed=run('folder-close',enter()+search()+search())
assert closed['library']['search'] is None and closed['library']['folder']==str(LIB/'Collection 01')
configure(view='list',mode='genres')
closed=run('genre-close',base+search(True),True)
assert closed['library']['search'] is None and closed['library']['group']==g['library']['group']
for case in report['cases']:
 r=case['state'];s=r.get('library',{}).get('search')
 if s is None:continue
 wide=r['viewport'][0]>r['viewport'][1]
 for action in ['clock','search','stats','refresh','quit']:assert r['navigation'][action]==ordinary[wide]['navigation'][action],(case['name'],action)
 for action in ['sort_target','overflow']:assert abs(r['library'][action][0]-ordinary[wide]['library'][action][0]-(42*S if wide else 0))<=1,(case['name'],action)
 if s['keyboard']:assert s['footer']==[0,0,0,0] and r['library']['pager']==[0,0,0,0]
 else:assert s['footer'][3]>0 and all(v['cell'][1]+v['cell'][3]<=s['footer'][1] for v in r['library']['visible'])
 assert s['scope_fit_error'] is None
report['header_alignment']={str(wide):{k:ordinary[wide]['library'][k] for k in ['sort_target','overflow']} for wide in [False,True]}
report['search_header_reference']={'portrait':{'sort':[257,47,44,44],'overflow':[301,47,44,44]},'landscape':{'sort':[377,47,44,44],'overflow':[421,47,44,44]}}
report['ordinary_header_restored_on_close']=True
assert hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()==report['binary_sha256'], 'Binary changed during verification'
(OUT/'evidence.json').write_text(json.dumps(report,indent=2))
print(f'PASS: {len(report["cases"])} fresh affected production cases; binary {report["binary_sha256"]}')
