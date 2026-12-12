#!/usr/bin/env python3
"""I4.6.D production management fixtures. Every filesystem is disposable.
Uses the existing sim.py runner, native worker and diagnostic receipts.
"""
import hashlib,json,shutil,subprocess,sys
from pathlib import Path
import sim
MICRO='--micro' in sys.argv
OUT=sim.out_dir('verso-i46d-micro' if MICRO else 'verso-i46d',clean=True,root='/private/tmp');LIB=OUT/'Library';LIB.mkdir()
source=sim.FIXTURES/'library3.epub'
STORAGE=OUT/'PickerStorage';(STORAGE/'Downloads'/'Reading').mkdir(parents=True)
for folder in ['Source','Destination','Archives','Clippings','Drafts','Empty 4','Empty 5','Empty 6','Empty 7']:(LIB/folder).mkdir()
sources=sorted((sim.ROOT.parent/'epub').glob('*.epub'));assert len(sources)>=18
for n,p in enumerate(sources[:18]):shutil.copy2(p,LIB/f'Book {n:02}.epub')
for name in ['A.epub','B.epub']:shutil.copy2(source,LIB/'Source'/name)
shutil.copy2(sim.FIXTURES/'library2.epub',LIB/'Destination'/'A.epub')
(LIB/'Archives'/'unsupported.bin').write_bytes(b'not a supported book');(LIB/'Archives'/'.hidden').write_bytes(b'hidden sentinel')
S=1236/360
report={'batch':'I4.6.D micro-refinement' if MICRO else 'I4.6.D','source_tree':subprocess.check_output(['git','write-tree'],cwd=sim.ROOT,text=True).strip(),'source_head':subprocess.check_output(['git','rev-parse','HEAD'],cwd=sim.ROOT,text=True).strip(),'binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'cases':[]}
def at(x,y):return f'{round(x*S)},{round(y*S)}'
def tap(r):return ['--tap',f'{r[0]+r[2]//2},{r[1]+r[3]//2}']
def long(r):return ['--long-press',f'{r[0]+r[2]//2},{r[1]+r[3]//2}']
def swipe(r):return ['--swipe',f'{r[0]+r[2]*4//5},{r[1]+r[3]//2},{r[0]+r[2]//5},{r[1]+r[3]//2}']
def run(name,steps=(),wide=False,folder=LIB,screen=None,empty=True,library=LIB):
 state=OUT/('state-'+name)
 seed=OUT/'state-root-seed'
 if seed.exists() and name!='root-seed' and library==LIB:
  shutil.copytree(seed,state)
  settings=json.loads((state/'settings.json').read_text());settings['show_empty_folders']=empty;(state/'settings.json').write_text(json.dumps(settings))
  (state/'library-navigation.json').write_text(json.dumps({'browse':'folders','folder':str(folder)}))
 else:sim.state(state,library,{'setup_complete':True,'show_empty_folders':empty}, {'library-navigation.json':{'browse':'folders','folder':str(folder)}})
 png=OUT/(name+'.png');sim.run(png,[*steps,'--settle'],state,None,size=((1648,1236),300) if wide else ((1236,1648),300),screen=screen,env={'VERSO_STORAGE':str(STORAGE),'VERSO_STORAGE_ROOT':str(STORAGE)},log=OUT/(name+'.log'))
 result=json.loads(png.with_suffix('.state.json').read_text());report['cases'].append({'name':name,'state':result});return result

def enter(wide=False):return ['--settle','--tap',at(451,202) if wide else at(216,457),'--settle']
def action(menu,label):return tap(next(a['rect'] for a in menu['actions'] if a['label']==label))
# Reuse the same visible geometry; no exhaustive browsing recapture.
base=run('root-seed',enter());source_tile=next(i['cell'] for i in base['library']['visible'] if i['name']=='Source')
widebase=run('wide-seed',enter(True),True);wide_source=next(i['cell'] for i in widebase['library']['visible'] if i['name']=='Source')
folder_menu=run('folder-menu',enter(True)+long(wide_source),True);assert folder_menu['folder_menu']['page']==1
# Eligible empty shelf entries use their full target and retain main density.
archive=next(i['cell'] for i in base['library']['empty']['visible'] if i['path'].endswith('/Archives'))
empty_menu=run('empty-menu-seed',enter()+long(archive));select=action(empty_menu['folder_menu'],'Select')
selected=run('selection-seed' if MICRO else 'selection',enter()+long(archive)+select);assert selected['management']['selected']==1
assert selected['library']['capacity']==base['library']['capacity']
if MICRO:
 selected_book=next(i['cell'] for i in selected['library']['visible'] if i['id'])
 selected=run('selection',enter()+long(archive)+select+tap(source_tile)+tap(selected_book))
 assert selected['management']['selected']==3
 assert selected['library']['capacity']==base['library']['capacity']

all_steps=enter()+long(archive)+select+tap(selected['management']['all'])
all_result=run('select-all',all_steps);assert all_result['management']['selected']==27,all_result['management']
clear=run('clear-all',all_steps+tap(all_result['management']['all']));assert clear['management']['selected']==0
# Real source book Move, with disabled whole book targets and forced destination shelf.
for wide in [False,True]:
 seed=run('source-seed-'+str(wide),enter(wide),wide,LIB/'Source',empty=False)
 book_cell=seed['library']['visible'][0]['cell']
 menu_steps=enter(wide)+long(book_cell)
 menu=run('book-menu-seed-'+str(wide),menu_steps,wide,LIB/'Source',empty=False)
 move_steps=menu_steps+action(menu['book_menu'],'Move')+['--settle','--tap',at(37,69)]
 root=run('carry-root-seed-'+str(wide),move_steps,wide,LIB/'Source',empty=False)
 assert root['management']['carrying'] and root['library']['empty']['count']>0
 dest=next(i['cell'] for i in root['library']['visible'] if i['name']=='Destination')
 dest_steps=move_steps+tap(dest)
 moving=run('move-landscape' if wide else 'move-portrait',dest_steps,wide,LIB/'Source',empty=False)
 assert moving['management']['paste_reason'] is None,moving['management']
 conflict=run('conflict-landscape' if wide else 'conflict',dest_steps+tap(moving['management']['paste']),wide,LIB/'Source',empty=False)
 assert conflict['conflict']['apply_all'] is False
 if MICRO:
  toggled=run('conflict-toggle-'+str(wide),dest_steps+tap(moving['management']['paste'])+tap(conflict['conflict']['all']),wide,LIB/'Source',empty=False)
  assert toggled['conflict']['apply_all'] is True
  for field in ['panel','text','footer','all','skip','keep']:assert toggled['conflict'][field]==conflict['conflict'][field]
  c=conflict['conflict'];assert c['footer']==c['keep'][1]-round(10*S)
  assert c['panel'][3]<round(210*S)

# Folder deletion only previews; unsupported-only is never called physically empty.
delete_steps=enter()+long(archive)+swipe(empty_menu['folder_menu']['panel'])
delete_menu=run('delete-menu-seed',delete_steps)
confirmation=run('delete',delete_steps+action(delete_menu['folder_menu'],'Delete…'))
assert confirmation['delete_confirmation']['impact']==[0,1,1,True]
assert (LIB/'Archives'/'unsupported.bin').exists()
name_menu=run('rename-menu-seed',enter()+long(archive)+swipe(empty_menu['folder_menu']['panel']))
rename_steps=enter()+long(archive)+swipe(empty_menu['folder_menu']['panel'])+action(name_menu['folder_menu'],'Rename…')
renaming=run('rename',rename_steps);assert renaming['name_editor']['draft']=='Archives'
assert renaming['name_editor']['submit'][1]+renaming['name_editor']['submit'][3]<=renaming['name_editor']['keyboard_rect'][1]
new_steps=enter()+long(archive)+action(empty_menu['folder_menu'],'New folder…')
new=run('new-folder',new_steps);assert new['name_editor']['draft']==''
if MICRO:
 assert new['name_editor']['submit_enabled'] is False
 empty=run('new-empty-submit',new_steps+tap(new['name_editor']['submit'])+['--edit','submit'])
 assert not empty['name_editor']['working'] and not empty['name_editor']['submit_enabled']
 invalid=run('new-invalid-submit',new_steps+['--text','bad/name','--edit','submit']+tap(new['name_editor']['submit']))
 assert invalid['name_editor']['draft']=='bad/name' and not invalid['name_editor']['working'] and not invalid['name_editor']['submit_enabled']
 badrename=run('rename-invalid-submit',rename_steps+['--edit','clear','--text','data.SDR','--edit','submit']+tap(renaming['name_editor']['submit']))
 assert badrename['name_editor']['draft']=='data.SDR' and not badrename['name_editor']['working'] and not badrename['name_editor']['submit_enabled']
 assert (LIB/'Archives'/'unsupported.bin').exists() and not (LIB/'bad').exists()

prefs=run('preferences',screen='settings/library',empty=False);assert prefs['roots']==[str(LIB)]
if MICRO:
 assert prefs['removal'][0]['enabled'] is False
 disabled=run('last-root-disabled',tap(prefs['removal'][0]['rect']),screen='settings/library',empty=False)
 assert disabled['roots']==prefs['roots'] and disabled['removal'][0]['enabled'] is False
 # The existing preference page retains its whole-row target and picker owner.
 page2=run('preference-page2',['--swipe',at(300,230)+','+at(30,230)],screen='settings/library',empty=False)
 progress=next(c['rect'] for c in page2['controls'] if c['label']=='Home progress')
 picker_steps=['--swipe',at(300,230)+','+at(30,230)]+tap([progress[0],progress[1],1,progress[3]])
 progress_picker=run('progress-picker',picker_steps,screen='settings/library',empty=False)
 assert progress_picker['progress_picker'] is not None
 value=next(a['rect'] for a in progress_picker['progress_picker']['actions'] if a['label']=='Pages left')
 saved=run('progress-saved',picker_steps+tap(value),screen='settings/library',empty=False)
 assert saved['progress_picker'] is None
 assert json.loads((OUT/'state-progress-saved'/'settings.json').read_text())['home_progress_mode']==1

add=next(c['rect'] for c in prefs['controls'] if c['label']=='Add Library folder')
picker_seed=run('picker-seed',tap(add),screen='settings/library',empty=False);assert picker_seed['path']==str(STORAGE)
row=picker_seed['list'];first=[row[0],row[1],row[2],round(44*S)]
picker=run('root-picker',tap(add)+tap(first),screen='settings/library',empty=False);assert picker['screen']=='FolderPicker' and picker['path']==str(STORAGE/'Downloads')

if MICRO:
 assert picker['up_label']=='Up to device storage' and picker['up']
 up=run('picker-up',tap(add)+tap(first)+tap(picker['up_rect']),screen='settings/library',empty=False)
 assert up['path']==str(STORAGE)
 # Long descriptions come from actual, legal long filenames, not injected labels.
 longlib=OUT/'LongLibrary';(longlib/'Source').mkdir(parents=True);(longlib/'Destination').mkdir()
 filename='Wide title words '*14+'.epub';assert len(filename.encode())<=255
 for d in ['Source','Destination']:shutil.copy2(source,longlib/d/filename)
 for wide in [False,True]:
  seed=run('long-source-'+str(wide),enter(wide),wide,longlib/'Source',empty=False,library=longlib)
  cell=seed['library']['visible'][0]['cell'];menu_steps=enter(wide)+long(cell)
  menu=run('long-menu-'+str(wide),menu_steps,wide,longlib/'Source',empty=False,library=longlib)
  carry_steps=menu_steps+action(menu['book_menu'],'Move')+['--settle','--tap',at(37,69)]
  carried=run('long-carry-'+str(wide),carry_steps,wide,longlib/'Source',empty=False,library=longlib)
  dest=next(i['cell'] for i in carried['library']['visible'] if i['name']=='Destination')
  dest_steps=carry_steps+tap(dest)
  moved=run('long-destination-'+str(wide),dest_steps,wide,longlib/'Source',empty=False,library=longlib)
  conflict=run('long-conflict-'+str(wide),dest_steps+tap(moved['management']['paste']),wide,longlib/'Source',empty=False,library=longlib)
  c=conflict['conflict'];short=next(v['state']['conflict'] for v in report['cases'] if v['name']==('conflict-landscape' if wide else 'conflict'))
  assert c['panel'][3]>short['panel'][3] and c['panel'][1]>=0 and c['keep'][1]+c['keep'][3]<=round((360 if wide else 480)*S)
  toggled=run('long-conflict-toggle-'+str(wide),dest_steps+tap(moved['management']['paste'])+tap(c['all']),wide,longlib/'Source',empty=False,library=longlib)
  assert toggled['conflict']['apply_all'] is True
  for field in ['panel','text','footer','all','skip','keep']:assert toggled['conflict'][field]==c[field]
  assert (longlib/'Source'/filename).exists() and (longlib/'Destination'/filename).exists()
report['binary_sha256_after']=hashlib.sha256(sim.VERSO.read_bytes()).hexdigest();assert report['binary_sha256']==report['binary_sha256_after']
(OUT/'evidence.json').write_text(json.dumps(report,indent=2));print('PASS:',len(report['cases']),'production management scenarios; final binary hash unchanged')
