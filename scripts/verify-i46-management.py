#!/usr/bin/env python3
"""I4.6.D production management fixtures. Every filesystem is disposable.
Uses the existing sim.py runner, native worker and diagnostic receipts.
"""
import hashlib,json,shutil,subprocess
from pathlib import Path
import sim
OUT=sim.out_dir('verso-i46d',clean=True,root='/private/tmp');LIB=OUT/'Library';LIB.mkdir()
source=sim.FIXTURES/'library3.epub'
STORAGE=OUT/'PickerStorage';(STORAGE/'Downloads'/'Reading').mkdir(parents=True)
for folder in ['Source','Destination','Archives','Clippings','Drafts','Empty 4','Empty 5','Empty 6','Empty 7']:(LIB/folder).mkdir()
sources=sorted((sim.ROOT.parent/'epub').glob('*.epub'));assert len(sources)>=18
for n,p in enumerate(sources[:18]):shutil.copy2(p,LIB/f'Book {n:02}.epub')
for name in ['A.epub','B.epub']:shutil.copy2(source,LIB/'Source'/name)
shutil.copy2(sim.FIXTURES/'library2.epub',LIB/'Destination'/'A.epub')
(LIB/'Archives'/'unsupported.bin').write_bytes(b'not a supported book');(LIB/'Archives'/'.hidden').write_bytes(b'hidden sentinel')
S=1236/360
report={'batch':'I4.6.D','source_head':subprocess.check_output(['git','rev-parse','HEAD'],cwd=sim.ROOT,text=True).strip(),'binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'cases':[]}
def at(x,y):return f'{round(x*S)},{round(y*S)}'
def tap(r):return ['--tap',f'{r[0]+r[2]//2},{r[1]+r[3]//2}']
def long(r):return ['--long-press',f'{r[0]+r[2]//2},{r[1]+r[3]//2}']
def swipe(r):return ['--swipe',f'{r[0]+r[2]*4//5},{r[1]+r[3]//2},{r[0]+r[2]//5},{r[1]+r[3]//2}']
def run(name,steps=(),wide=False,folder=LIB,screen=None,empty=True):
 state=OUT/('state-'+name)
 seed=OUT/'state-root-seed'
 if seed.exists() and name!='root-seed':
  shutil.copytree(seed,state)
  settings=json.loads((state/'settings.json').read_text());settings['show_empty_folders']=empty;(state/'settings.json').write_text(json.dumps(settings))
  (state/'library-navigation.json').write_text(json.dumps({'browse':'folders','folder':str(folder)}))
 else:sim.state(state,LIB,{'setup_complete':True,'show_empty_folders':empty}, {'library-navigation.json':{'browse':'folders','folder':str(folder)}})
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
selected=run('selection',enter()+long(archive)+select);assert selected['management']['selected']==1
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
prefs=run('preferences',screen='settings/library',empty=False);assert prefs['roots']==[str(LIB)]
add=next(c['rect'] for c in prefs['controls'] if c['label']=='Add Library folder')
picker_seed=run('picker-seed',tap(add),screen='settings/library',empty=False);assert picker_seed['path']==str(STORAGE)
row=picker_seed['list'];first=[row[0],row[1],row[2],round(44*S)]
picker=run('root-picker',tap(add)+tap(first),screen='settings/library',empty=False);assert picker['screen']=='FolderPicker' and picker['path']==str(STORAGE/'Downloads')
report['binary_sha256_after']=hashlib.sha256(sim.VERSO.read_bytes()).hexdigest();assert report['binary_sha256']==report['binary_sha256_after']
(OUT/'evidence.json').write_text(json.dumps(report,indent=2));print('PASS:',len(report['cases']),'production management scenarios; final binary hash unchanged')
