#!/usr/bin/env python3
"""Fresh final-binary I4.4 receipts; isolated fixtures, shared simulator helpers."""
import hashlib,json,os,shutil
from pathlib import Path
import sim
OUT=Path(os.environ.get('VERSO_I44_REFINEMENT',str(sim.work_dir() / 'verso-i44-refinement')))
OUT.mkdir(exist_ok=True)
BOOKS=sim.work_dir() / 'verso-i44-final/fixtures'
# Reuse persisted fixtures, never prior results or the prior executable.
assert BOOKS.exists(), 'Run verify-reader-annotations.py first to create the disposable fixture.'
(OUT/'runtime').mkdir(exist_ok=True)
shutil.copy2(sim.VERSO,OUT/'runtime/verso');sim.VERSO=OUT/'runtime/verso'
report={'binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'fixture_source':str(BOOKS),'cases':[]}
def center(r):x,y,w,h=r;return ['--tap',f'{x+w//2},{y+h//2}']
def tap(x,y):return ['--tap',f'{round(x*1236/360)},{round(y*1236/360)}']
def run(name,steps,wide=False,data=None,device='pw5'):
 if data is None:data=sim.state(OUT/'state'/name,BOOKS,{'orientation':'landscape' if wide else 'portrait','koreader_progress':False})
 png=OUT/(name+'.png')
 sim.run(png,[*steps,'--settle'],data,BOOKS,device=device,log=OUT/(name+'.log'),env={'XDG_DATA_HOME':str(data/'xdg'),'TMPDIR':str(sim.TEMP_DIR),'VERSO_CACHE':str(data/'cache'),'VERSO_SIM_LIGHT':'none'})
 st=json.loads(png.with_suffix('.state.json').read_text());report['cases'].append({'name':name,'state':st});(OUT/'production.json').write_text(json.dumps(report,indent=2)+'\n');print(name,st['overlay'],flush=True);return st
def fixture(name,source='paged',wide=False,rotate=False):
 data=OUT/'state'/name;shutil.copytree(sim.work_dir() / 'verso-i44-final/state'/source,data,dirs_exist_ok=True)
 p=json.loads((data/'settings.json').read_text());p.update(orientation='landscape' if wide else 'portrait',auto_rotate='all' if rotate else 'off');(data/'settings.json').write_text(json.dumps(p));return data
def notes(wide=False):
 w,h=(1648,1236) if wide else (1236,1648)
 return ['--swipe',f'{w//2},{h-4},{w//2},{h-500}','--settle',*sim.Screen(w,h,300).menu_button(1),'--settle']
opening=['--book',str(BOOKS/'selection.epub'),'--settle']
passage=[*opening,'--hold-drag','189,110,498,223','--settle']
if '--extra' not in __import__('sys').argv:
 for wide in [False,True]:
  suffix='landscape' if wide else 'portrait'
  selected=run('selection-'+suffix,passage,wide)
  actions=selected['passage_actions']['actions'];assert [a['label'] for a in actions]==(['Dict','Wiki','Translate','Search','Extend','Note','Highlight'] if wide else ['Search','Extend','Note','Highlight','Dict','Wiki','Translate'])
  act={a['label']:a['rect'] for a in actions}
  extended=run('extend-'+suffix,[*passage,*center(act['Extend'])],wide);assert extended['selection']['range']==selected['selection']['range']
  data=fixture('notes-'+suffix,wide=wide)
  listing=[*opening,*notes(wide)]
  lst=run('notes-'+suffix,listing,wide,data)
  a=lst['annotations'];assert a['mode']=='list' and not a['pagination_fit_error']
  assert a['list_rect'][1]==round(44*1236/360)
  menu_steps=[*listing,*center(a['overflow'])]
  menu=run('overflow-'+suffix,menu_steps,wide,data);assert len(menu['annotations']['menu'])==2
  source=[*menu_steps,*center(menu['annotations']['menu'][0])]
  src=run('import-'+suffix,source,wide,data);assert src['annotations']['mode']=='import'
  keyboard=[*source,*tap(160,106)]
  kb=run('import-keyboard-'+suffix,keyboard,wide,data);assert kb['annotations']['keyboard']
  literal=[*keyboard,'--edit','clear','--text','/literal (draft)/metadata.epub.lua','--edit','left','--text','!']
  lit=run('import-literal-'+suffix,literal,wide,data);assert 'literal (draft)' in lit['annotations']['path'] and '!' in lit['annotations']['path']
  submit=run('import-no-keyboard-submit-'+suffix,[*literal,'--edit','submit'],wide,data);assert submit['annotations']['keyboard'] and submit['annotations']['path']==lit['annotations']['path']
  hidden=run('import-keyboard-hidden-'+suffix,[*literal,'--edit','dismiss'],wide,data);assert not hidden['annotations']['keyboard'] and hidden['annotations']['path']==lit['annotations']['path']
  bad=run('import-validation-'+suffix,[*literal,*center(lit['annotations']['primary'])],wide,data);assert bad['annotations']['mode']=='import' and not bad['annotations']['keyboard']
  exported=run('export-'+suffix,[*menu_steps,*center(menu['annotations']['menu'][1])],wide,data);assert exported['annotations']['mode']=='export'
  tabs=a['tabs'];filtered=run('notes-filter-'+suffix,[*listing,*center(tabs[2])],wide,data);assert filtered['annotations']['filter']==2
  swiped=run('notes-swipe-'+suffix,[*listing,'--swipe','600,450,600,850'],wide,data);assert swiped['annotations']['filter']==0 and swiped['presented']==lst['presented']
  if a['rows']:
   detail=[*listing,*center(a['rows'][0]['rect'])]
   d=run('detail-buttons-only-'+suffix,[*detail,'--swipe','600,450,600,850'],wide,data);assert d['annotations']['mode']=='detail' and d['annotations']['detail_page']==0 and d['presented']==lst['presented']
  image=['--book',str(BOOKS/'images.epub'),'--settle']
  origin=run('image-origin-'+suffix,image,wide)
  view=[*image,'--long-press',('618,577' if not wide else '618,440')]
  v=run('image-auto-trim-'+suffix,view,wide);assert v['overlay']=='image' and v['image_viewer']['trimmed'] and v['transient_notice'] is None
  c=v['image_viewer'];assert c['trim'][2:]==c['fit'][2:]
  assert (c['in'][1]<c['out'][1]) if wide else (c['out'][0]<c['in'][0])
  restore=[*view,*center(c['trim'])]
  r=run('image-restore-'+suffix,restore,wide);assert not r['image_viewer']['trimmed'] and r['transient_notice']=='Original margins restored'
  trimmed=run('image-trim-'+suffix,[*restore,*center(c['trim'])],wide);assert trimmed['image_viewer']==v['image_viewer'] and trimmed['transient_notice']=='White margins trimmed'
  zoom=[*view,*center(c['in']),*center(c['in'])]
  z=run('image-zoom-'+suffix,zoom,wide);assert z['image_viewer']['zoom']==2 and z['presented']==origin['presented']
  pan=run('image-pan-rotate-'+suffix,[*zoom,'--swipe','900,500,400,500',*center(c['rotate'])],wide);assert pan['image_viewer']['rotated'] and pan['presented']==origin['presented']
  hidden=run('image-hidden-controls-'+suffix,[*zoom,*tap(180,160),*center(c['in'])],wide);assert hidden['image_viewer']['zoom']==2 and hidden['image_viewer']['chrome']
  close=run('image-fit-close-'+suffix,[*zoom,*center(c['fit']),*center(c['close'])],wide);assert close['overlay']=='none' and close['presented']==origin['presented']
 # Retained context across rotation, using the actual accelerometer path.
 data=fixture('rotation',rotate=True)
 rot=run('notes-rotation',[*opening,*notes(),'--turn','landscape'],data=data,device='oasis3');assert rot['viewport'][0]>rot['viewport'][1] and rot['annotations']['mode']=='list'
else:
 report=json.loads((OUT/'production.json').read_text())
 assert report['binary_sha256']==hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()
# Fresh durability/navigation and matched-state supplementary receipts.
def records(data):
 m=json.loads(next((data/'annotations').glob('book-*.json')).read_text())
 return [json.loads((data/'annotations'/(i+'.json')).read_text()) for i in m['records']]
for wide in [False,True]:
 suffix='landscape' if wide else 'portrait'
 data=fixture('transfer-final-'+suffix,wide=wide)
 listing=[*opening,*notes(wide)]
 lst=run('transfer-list-'+suffix,listing,wide,data)
 menu_steps=[*listing,*center(lst['annotations']['overflow'])]
 m=run('transfer-menu-'+suffix,menu_steps,wide,data)
 source=[*menu_steps,*center(m['annotations']['menu'][0])]
 src=run('transfer-source-'+suffix,source,wide,data)
 preview=[*source,*center(src['annotations']['primary'])]
 p=run('transfer-preview-'+suffix,preview,wide,data)
 before=len(records(data))
 confirmed=run('transfer-confirmed-'+suffix,[*preview,*center(p['annotations']['primary'])],wide,data)
 assert confirmed['annotations']['mode']=='list' and len(records(data))==before+1
 again=run('transfer-idempotent-'+suffix,[*preview,*center(p['annotations']['primary'])],wide,data)
 assert len(records(data))==before+1
 exported=run('transfer-export-'+suffix,[*menu_steps,*center(m['annotations']['menu'][1])],wide,data)
 assert exported['annotations']['mode']=='export' and list((data/'exports').glob('*.md'))
# Native create -> acknowledged save -> restart, without recapturing the unchanged editor.
shutil.rmtree(OUT/'state'/'save-final',ignore_errors=True)
data=sim.state(OUT/'state'/'save-final',BOOKS,{'koreader_progress':False})
sel=run('save-selection',passage,data=data)
a=next(a['rect'] for a in sel['passage_actions']['actions'] if a['label']=='Note')
saved=run('save-acknowledged',[*passage,*center(a),'--text','Final refinement durable note.','--edit','dismiss',*tap(305,454)],data=data)
assert saved['annotation_count']==1 and saved['overlay']=='none' and records(data)[0]['note']=='Final refinement durable note.'
restarted=run('save-restarted',opening,data=data);assert restarted['annotation_count']==1 and records(data)[0]['note']=='Final refinement durable note.'
nav=fixture('navigation-final',source='navigation')
nav_open=[*opening,'--key','next','--settle']
origin=run('navigation-origin',nav_open,data=nav)
listing=[*nav_open,*notes()]
l=run('navigation-list',listing,data=nav)
detail=[*listing,*center(l['annotations']['rows'][0]['rect'])]
d=run('navigation-detail',detail,data=nav)
jump=[*detail,*center(d['annotations']['primary'])]
j=run('navigation-jump',jump,data=nav);assert j['overlay']=='none' and j['presented']['page']<origin['presented']['page']
r=run('navigation-restart',opening,data=nav);assert r['presented']['position']==j['presented']['position']
# Matched 52B crop/zoom and successful margin feedback in the same frame.
image=['--book',str(BOOKS/'images.epub'),'--settle','--long-press','618,440']
v=run('matched-landscape-base',image,True)
c=v['image_viewer'];steps=[*image,*center(c['in']),*center(c['in']),*center(c['trim']),*center(c['trim'])]
m=run('matched-landscape-feedback',steps,True)
assert m['image_viewer']['zoom']==2 and m['image_viewer']['trimmed'] and m['transient_notice']=='White margins trimmed'
# Device orientation rebuild keeps the same image and zoom, then closes to Reader.
rotation=sim.state(OUT/'state'/'image-adaptation',BOOKS,{'auto_rotate':'all','koreader_progress':False})
image_portrait=['--book',str(BOOKS/'images.epub'),'--settle','--long-press','618,577']
c=json.loads((OUT/'image-auto-trim-portrait.state.json').read_text())['image_viewer']
steps=[*image_portrait,*center(c['in']),*center(c['in']),'--turn','landscape','--settle']
adapted=run('image-viewport-adaptation',steps,data=rotation,device='oasis3')
assert adapted['viewport'][0]>adapted['viewport'][1] and adapted['image_viewer']['zoom']==2
closed=run('image-adapted-close',[*steps,*center(adapted['image_viewer']['close'])],data=rotation,device='oasis3')
assert closed['overlay']=='none' and closed['presented']['position']==adapted['presented']['position']
report['passed']=True;(OUT/'production.json').write_text(json.dumps(report,indent=2)+'\n')
print('PASS',len(report['cases']),report['binary_sha256'])
