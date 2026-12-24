#!/usr/bin/env python3
"""I4.4 production Reader receipts using disposable fixtures and shared sim helpers.
Build first. The pinned binary, transient captures and detailed state stay in OUT.
No user state, Kindle, deployment or packaging is accessed.
"""
import sys,json,os,shutil
from pathlib import Path
import sim
out=Path(os.environ.get('VERSO_I44_OUT',str(sim.work_dir() / 'verso-i44')));out.mkdir(exist_ok=True)
books=out/'fixtures';books.mkdir(exist_ok=True)
for name in ['selection.epub','images.epub','text.pdf','comic.cbz']:
 shutil.copy2(sim.FIXTURES/name,books/name)
s=1236/360
def tap(x,y):return ['--tap',f'{round(x*s)},{round(y*s)}']
opening=['--book',str(books/'selection.epub'),'--settle']
passage=[*opening,'--hold-drag',f'{round(55*s)},{round(32*s)},{round(145*s)},{round(65*s)}','--settle']
def run(name,steps,wide=False,data=None,checkpoints=None,device="pw5"):
 data=data or sim.state(out/'state'/name,books,{'orientation':'landscape' if wide else 'portrait','koreader_progress':False})
 png=out/(name+'.png');sim.run(png,[*steps,'--settle'],data,books,device=device,log=out/(name+'.log'),env={'XDG_DATA_HOME':str(data/'xdg'),'TMPDIR':str(sim.TEMP_DIR),'VERSO_CACHE':str(data/'cache'),'VERSO_SIM_LIGHT':'none'},checkpoints=checkpoints)
 state=json.loads(png.with_suffix('.state.json').read_text());print(name,json.dumps({k:state.get(k) for k in ['overlay','annotation_count','annotations','recovery','ready']})[:1500],flush=True);return state

import hashlib
cases=[]
source_binary=sim.VERSO
runtime=out/'runtime';runtime.mkdir(exist_ok=True);shutil.copy2(source_binary,runtime/'verso');sim.VERSO=runtime/'verso'
sha=lambda p:hashlib.sha256(Path(p).read_bytes()).hexdigest()
report={'binary_sha256':sha(sim.VERSO),'cases':cases}
original_run=run
def run(name,steps,wide=False,data=None,checkpoints=None,device="pw5"):
 st=original_run(name,steps,wide,data,checkpoints,device)
 cases.append({'name':name,'state':st});(out/'production.json').write_text(json.dumps(report,indent=2)+'\n');return st
def center(r):x,y,w,h=r;return ['--tap',f'{x+w//2},{y+h//2}']
menu_open=['--swipe',f'{round(180*s)},{round(478*s)},{round(180*s)},{round(330*s)}','--settle']
def notes():return [*menu_open,*sim.Screen(1236,1648,300).menu_button(1),'--settle']
def records(data):
 files=list((data/'annotations').glob('book-*.json'));assert len(files)==1,files
 manifest=json.loads(files[0].read_text());return [json.loads((data/'annotations'/(i+'.json')).read_text()) for i in manifest['records']]
data=sim.state(out/'state'/'production',books,{'koreader_progress':False})
sel=run('selection',passage,data=data);assert sel['overlay']=='selection'
act={a['label']:a['rect'] for a in sel['passage_actions']['actions']}
editor=[*passage,*center(act['Note']),'--text','A note about the passage.','--edit','submit','--text','Second line.']
ed=run('editor',editor,data=data);assert ed['annotations']['draft'].count('\n')==1
save=[*editor,*center(ed['annotations']['save'])]
saved=run('note-created',save,data=data);assert saved['annotation_count']==1 and saved['overlay']=='none';a=records(data)[0];assert a['note']=='A note about the passage.\nSecond line.'
# Restart opens the actual persisted anchor and Notes through the Reader Menu.
listing=[*opening,*notes()]
lst=run('notes-list',listing,data=data);assert lst['annotations']['mode']=='list'
row=lst['annotations']['rows'][0]['rect'];detail=[*listing,*center(row)]
d=run('annotation-detail',detail,data=data);assert d['annotations']['mode']=='detail'
edit=[*detail,*tap(210,450),'--text',' Edited.']
e=run('edit-existing',edit,data=data);assert e['annotations']['mode']=='editor'
updated=run('note-updated',[*edit,*center(e['annotations']['save'])],data=data);assert updated['annotations']['mode']=='detail';assert len(records(data))==1 and records(data)[0]['note'].endswith(' Edited.')
# Image controls are derived from the rendered production view.
image_open=['--book',str(books/'images.epub'),'--settle']
origin=run('image-origin',image_open)
viewer=[*image_open,'--long-press',f'{round(180*s)},{round(168*s)}']
v=run('viewer',viewer);assert v['overlay']=='image';controls=v['image_viewer']
z=run('image-zoom-pan',[*viewer,*center(controls['in']),*center(controls['in']),'--swipe',f'{round(280*s)},{round(200*s)},{round(100*s)},{round(200*s)}']);assert z['image_viewer']['zoom']==2 and z['presented']==origin['presented']
f=run('image-fit-close',[*viewer,*center(controls['in']),*center(controls['fit']),*center(controls['close'])]);assert f['overlay']=='none' and f['presented']==origin['presented']


# The independent landscape compositions use actual Reader-owned actions.
wide_sel=run('selection-landscape',passage,wide=True)
wide_note=next(a['rect'] for a in wide_sel['passage_actions']['actions'] if a['label']=='Note')
wide_editor=run('editor-landscape',[*passage,*center(wide_note),'--text','A landscape note.','--edit','submit','--text','Another line.'],wide=True)
assert wide_editor['annotations']['mode']=='editor' and wide_editor['annotations']['keyboard']

# Editing to blank is a confirmed note-only removal, retaining the highlight.
blank=[*detail,*tap(210,450),'--edit','clear','--edit','dismiss']
b=run('blank-note-confirmation',[*blank,*tap(305,454)],data=data);assert b['annotations']['prompt']
# Prompt geometry is retained in the production receipt for action routing.
removed_note=run('blank-note-removed',[*blank,*tap(305,454),*center(b['annotations']['dialog'][1])],data=data)
assert len(records(data))==1 and records(data)[0]['note'] is None
# Native range deduplication and durable removal confirmation.
dedup=run('identical-range-dedup',[*passage,*center(act['Highlight'])],data=data);assert len(records(data))==1
prompt=run('highlight-remove-prompt',[*detail,*center(d['annotations']['remove'])],data=data);assert prompt['annotations']['prompt'] and len(records(data))==1
removed=run('highlight-removed',[*detail,*center(d['annotations']['remove']),*center(prompt['annotations']['dialog'][1])],data=data);assert removed['annotation_count']==0 and records(data)==[]
# Bookmark creation and reopen use document anchors, including fixed formats.
for name in ['selection.epub','text.pdf','comic.cbz']:
 key=name.split('.')[0]+'-bookmark';folder=sim.state(out/'state'/key,books,{'koreader_progress':False})
 op=['--book',str(books/name),'--settle']
 menu=run(key+'-menu', [*op,*menu_open],data=folder)
 marked=run(key,[*op,*menu_open,*center(menu['menu_header']['bookmark']),*tap(8,180)],data=folder)
 assert marked['annotation_count']==1
 mark=records(folder)[0];assert mark['kind']=='bookmark' and mark['range']['start']
 reopened=run(key+'-restart',op,data=folder);assert records(folder)[0]['range']==mark['range']
 if name!='selection.epub':
  held=run(key+'-no-text-selection',[*op,'--hold-drag','200,200,700,400'],data=folder);assert held['selection'] is None
# Actual native selections and successful note saves create a multipage collection.
paged=sim.state(out/'state'/'paged',books,{'koreader_progress':False,'auto_rotate':'all'})
for i in range(4):
 select=[*opening,'--hold-drag',f'{round(45*s)},{round(105*s)},{round(225*s)},{round((170+18*i)*s)}','--settle']
 steps=[*select,*center(act['Note']),'--text',('Collection note '+str(i)+' with long content. ')*12,*center(ed['annotations']['save'])]
 created=run('collection-create-'+str(i),steps,data=paged);assert created['annotation_count']==i+1
before_ranges=[a['range'] for a in records(paged)]
reflow=run('annotation-typography-reflow',[*opening,*menu_open,*sim.Screen(1236,1648,300).menu_button(2),*tap(260,352),*tap(320,408),*tap(8,150)],data=paged)
assert [a['range'] for a in records(paged)]==before_ranges
base=run('collection-list',listing,data=paged);assert base['annotations']['pages']>1
# Swipes are down-latched, mode-aware, bounded, and preserve the Reader anchor.
for mode in ['horizontal','vertical','both']:
 settings=json.loads((paged/'settings.json').read_text());settings['pagination_swipe']=mode;(paged/'settings.json').write_text(json.dumps(settings))
 moved=run('collection-swipe-'+mode,[*listing,'--swipe',f'{round(180*s)},{round(160*s)},{round(180*s)},{round(270*s)}'],data=paged)
 expected=base['annotations']['page']-(mode!='horizontal')
 assert moved['annotations']['page']==expected and moved['presented']==base['presented']
wide=run('notes-rotation',[*listing,'--turn','landscape','--settle'],data=paged,device='oasis3');assert wide['viewport'][0]>wide['viewport'][1] and wide['annotations']['mode']=='list'
# Image orientation retains the decoded source, zoom and image-space pan anchor.
rot=sim.state(out/'state'/'image-rotation',books,{'auto_rotate':'all','koreader_progress':False})
rv=run('image-rotation',[*viewer,*center(controls['in']),*center(controls['in']),'--turn','landscape','--settle'],data=rot,device='oasis3')
assert rv['viewport'][0]>rv['viewport'][1] and rv['image_viewer']['zoom']==2 and rv['overlay']=='image'
# A new editor cancels without creating a record, and sleep retains its draft.
cancel_data=sim.state(out/'state'/'cancel',books,{'koreader_progress':False})
cancel=run('dirty-close-prompt',[*editor,*tap(338,22)],data=cancel_data);assert cancel['annotations']['prompt'] and cancel['annotation_count']==0
cancelled=run('dirty-close-discard',[*editor,*tap(338,22),*center(cancel['annotations']['dialog'][1])],data=cancel_data);assert cancelled['annotation_count']==0 and cancelled['overlay']=='none'
slept=run('editor-sleep-draft',[*editor,'--sleep','--wake'],data=cancel_data);assert slept['annotations']['draft']==ed['annotations']['draft']
# Range adjustment and cross-page extension use the real selection owner.
initial=next(c['state'] for c in cases if c['name']=='selection')
last=initial['selection']['rects'][-1]
hx,hy=last[0]+last[2],last[1]+last[3]+round(4.5*s)
adjusted=run('selection-handle-adjustment',[*passage,'--swipe',f'{hx},{hy},{hx+round(35*s)},{hy+round(30*s)}'])
assert adjusted['selection']['range']['start']==initial['selection']['range']['start']
assert adjusted['selection']['range']['end']!=initial['selection']['range']['end'] and adjusted['presented']==initial['presented']
extend=[*passage,*center(act['Extend']),*tap(240,452),'--settle',*tap(180,120),'--settle']
extended=run('selection-extend-cross-page',extend);assert extended['presented']['page']>initial['presented']['page']
restored=run('selection-extend-cancel',[*extend,*tap(40,452)])
assert restored['selection']['range']==initial['selection']['range'] and restored['presented']['page']==initial['presented']['page']
# Detail navigates only once the worker resolves the saved document anchor.
nav=shutil.copytree(paged,out/'state'/'navigation',dirs_exist_ok=True)
prefs=json.loads((nav/'settings.json').read_text());prefs['orientation']='portrait';(nav/'settings.json').write_text(json.dumps(prefs))
nav_open=[*opening,'--key','next','--settle']
nav_origin=run('annotation-navigation-origin',nav_open,data=nav)
nav_list_steps=[*nav_open,*notes()]
nav_list=run('annotation-navigation-list',nav_list_steps,data=nav)
nav_detail_steps=[*nav_list_steps,*center(nav_list['annotations']['rows'][0]['rect'])]
nav_detail=run('annotation-navigation-detail',nav_detail_steps,data=nav)
jumped=run('annotation-go-to-passage',[*nav_detail_steps,*center(nav_detail['annotations']['primary'])],data=nav)
assert jumped['overlay']=='none' and jumped['presented']['page']<nav_origin['presented']['page']
restarted=run('annotation-jump-restart',opening,data=nav)
assert restarted['presented']['position']==jumped['presented']['position']

# Required-save failure is an ordinary manifest temporary-path error on a copy.
failed_data=sim.state(out/'state'/'failed-save',books,{'koreader_progress':False})
run('failure-baseline',save,data=failed_data)
manifest=next((failed_data/'annotations').glob('book-*.json'));before=manifest.read_bytes();block=Path(str(manifest)+'.tmp')
inject=out/'annotation-inject.ready';repair=out/'annotation-repair.ready'
for marker in [inject,repair]:marker.unlink(missing_ok=True)
observed={}
def fail(_):block.mkdir()
def repair_save(_):
 st=json.loads((out/'annotation-save-recovery.state.json').read_text())
 assert st['annotation_error'] and st['annotations']['mode']=='editor' and st['annotations']['draft'].endswith(' retry draft')
 assert manifest.read_bytes()==before
 observed['failed_snapshot']=st
 block.rmdir()
# Start from the existing annotation so a retry must update exactly once.
failure_steps=[*editor,'--text',' retry draft','--checkpoint',str(inject),*center(ed['annotations']['save']),'--settle','--checkpoint',str(repair),*tap(270,450)]
recovered=run('annotation-save-recovery',failure_steps,data=failed_data,checkpoints={inject:fail,repair:repair_save})
assert recovered['annotation_error'] is None and len(records(failed_data))==1 and records(failed_data)[0]['note'].endswith(' retry draft')
report['recovery']=observed
report['passed']=True
(out/'production.json').write_text(json.dumps(report,indent=2)+'\n')
print(f'{len(cases)} production scenarios passed',flush=True)

# Verify the existing one-way transfer owners on a separate disposable copy.
scale=1236/360
source=out/'state'/'paged';data=out/'state'/'transfer'
shutil.copytree(source,data,dirs_exist_ok=True)
prefs=json.loads((data/'settings.json').read_text());prefs['orientation']='portrait';prefs['auto_rotate']='off';(data/'settings.json').write_text(json.dumps(prefs))
def recs():
 manifest=next((data/'annotations').glob('book-*.json'));m=json.loads(manifest.read_text());return [json.loads((data/'annotations'/(i+'.json')).read_text()) for i in m['records']]
a=recs()[0];lua=json.dumps
path=books/'selection.sdr'/'metadata.epub.lua';path.parent.mkdir(exist_ok=True)
path.write_text('return {annotations={{drawer="lighten",pos0='+lua(a['range']['start'])+',pos1='+lua(a['range']['end'])+',text='+lua(a['quotation'])+',note="A native import note",datetime="2026-11-15 00:00:00",chapter="Fixture"}}}')
before=path.read_bytes()
def run(name,steps):
 png=out/(name+'.png')
 sim.run(png,[*steps,'--settle'],data,books,device='pw5',log=out/(name+'.log'),env={'XDG_DATA_HOME':str(data/'xdg'),'TMPDIR':str(sim.TEMP_DIR),'VERSO_CACHE':str(data/'cache'),'VERSO_SIM_LIGHT':'none'})
 state=json.loads(png.with_suffix('.state.json').read_text());report['cases'].append({'name':name,'state':state});(out/'production.json').write_text(json.dumps(report,indent=2)+'\n');print(name,state['overlay'],state['annotations']['mode'] if state['annotations'] else None,flush=True);return state
l=run('transfer-list',listing)
source_steps=[*listing,*tap(38,458)]
source_state=run('import-source',source_steps);assert source_state['annotations']['mode']=='import'
preview_steps=[*source_steps,*center(source_state['annotations']['primary'])]
p=run('import-preview',preview_steps);assert p['annotations']['mode']=='import'
count=len(recs())
imported=run('import-confirmed',[*preview_steps,*center(p['annotations']['primary'])]);assert len(recs())==count+1 and imported['annotations']['mode']=='list' and path.read_bytes()==before
again=run('import-idempotent',[*preview_steps,*center(p['annotations']['primary'])]);assert len(recs())==count+1
exported=run('export-result',[*listing,*tap(106,458)]);assert exported['annotations']['mode']=='export'
files=list((data/'exports').glob('*.md'));assert len(files)==1 and a['quotation'] in files[0].read_text()
report['transfer_passed']=True;(out/'production.json').write_text(json.dumps(report,indent=2)+'\n')
