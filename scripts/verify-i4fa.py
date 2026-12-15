#!/usr/bin/env python3
"""I4.F-A: lean production-path recovery receipts with isolated filesystem faults.

Uses the existing simulator checkpoint seam. No live provider/device/KOReader
inputs; credentials and all storage are synthetic. Run after cargo build.
"""
from pathlib import Path
import hashlib
import json
import os
import shutil
import subprocess
import tempfile
from PIL import Image, ImageDraw
import sim

OUT = Path(tempfile.mkdtemp(prefix='verso-i4fa-', dir='/private/tmp'))
ART = sim.ROOT.parent / 'Verso Reader Redesign/artifacts/i4fa'
ART.mkdir(parents=True, exist_ok=True)
LIB = sim.books(OUT/'storage/Books', 'selection.epub')
(OUT/'no-koreader').mkdir()
(OUT/'runtime').mkdir()
shutil.copy2(sim.VERSO, OUT/'runtime/verso')
sim.VERSO = OUT/'runtime/verso'
sha = lambda p: hashlib.sha256(Path(p).read_bytes()).hexdigest()
source_files=sorted([*sim.ROOT.glob('crates/**/*.rs'),sim.ROOT/'Cargo.toml',sim.ROOT/'Cargo.lock'])
source_sha256=hashlib.sha256(b''.join(str(p.relative_to(sim.ROOT)).encode()+b'\0'+p.read_bytes()+b'\0' for p in source_files)).hexdigest()
report = {'source_sha256':source_sha256,'binary_sha256': sha(sim.VERSO), 'script_sha256': sha(__file__),
          'fixture_root': str(OUT), 'cases': [], 'source_head': subprocess.check_output(['git','rev-parse','HEAD'],cwd=sim.ROOT,text=True).strip(),
          'scope': 'Actual desktop binary and production owners, copied EPUB and ordinary temporary-path write blockers. Simulated platform; no physical/provider/real KOReader acceptance.'}
images = {}

def tap(rect):
    if isinstance(rect, dict): rect = [rect[k] for k in ['x','y','w','h']]
    x,y,w,h = rect
    return ['--tap',f'{x+w//2},{y+h//2}']

def point(x,y,wide=False):
    return ['--tap',f'{round(x*1236/360)},{round(y*1236/360)}']

def run(name, data, steps, wide=False, screen=None, controls=None, keep=False):
    png = OUT/(name+'.png')
    end=OUT/(name+'-captured.checkpoint')
    checkpoints=dict(controls or {})
    checkpoints[end]=lambda process:process.kill()
    sim.run(png, [*steps,'--settle','--checkpoint',str(end)], data, LIB, device='pw5',screen=screen,
            env={'VERSO_STORAGE':str(OUT/'storage'),'VERSO_KOREADER':str(OUT/'no-koreader'),
                 'VERSO_CACHE':str(OUT/'cache'),'VERSO_TMP':str(OUT/'tmp'),
                 'XDG_DATA_HOME':str(OUT/'xdg'),'TMPDIR':'/private/tmp'},
            checkpoints=checkpoints,codes=(-9,),log=OUT/(name+'.log'))
    state = json.loads(png.with_suffix('.state.json').read_text())
    assert 'synthetic-private' not in json.dumps(state)
    report['cases'].append({'name':name,'state':state,'image_sha256':sha(png),'steps':steps,'exit':'SIGKILL after captured headless checkpoint; no normal-exit durability claim'})
    (ART/'runtime-receipt.json').write_text(json.dumps(report,indent=2,ensure_ascii=False)+'\n')
    if keep: images[name]=(png,(480,360) if wide else (360,480))
    print(name,flush=True)
    return state

def fresh(name, wide=False, literata=False, dark=False, bars=True, more=None):
    settings={'setup_done':True,'koreader_progress':False,'check_updates':False,
              'orientation':'landscape' if wide else 'portrait','dark_mode':dark,
              'page_layout':{'top':{'on':False},'bottom':{'on':bars,'slots':['chapter_title','page_total','percent']},'progress':'bottom' if bars else 'off','standalone_line':True}}
    if literata: settings['ui_font']={'name':'Literata','file':str(sim.ROOT/'assets/fonts/Literata-Regular.ttf')}
    settings.update(more or {})
    return sim.state(OUT/name,LIB,settings)

# One native selection supplies semantic production controls rather than hand-made state.
opening=['--book',str(LIB/'selection.epub'),'--settle']
select=[*opening,'--hold-drag',f'{round(55*1236/360)},{round(32*1236/360)},{round(145*1236/360)},{round(65*1236/360)}','--settle']
base=fresh('selection')
selection=run('selection-controls',base,select)
actions={a['label']:a['rect'] for a in selection['passage_actions']['actions']}
editor=[*select,*tap(actions['Note']),'--text','A retained recovery draft']
ed=run('note-editor-controls',base,editor)

# Notes failed save -> Keep editing -> explicit persistent entry -> failed retry
# -> repair exact temporary blocker -> successful durable retry.
data=fresh('notes')
run('notes-baseline',data,[*editor,*tap(ed['annotations']['save'])])
manifest=next((data/'annotations').glob('book-*.json'))
block=Path(str(manifest)+'.tmp')
marker=OUT/'notes-inject'
seq=[*editor,'--text',' revised','--checkpoint',str(marker),*tap(ed['annotations']['save']),'--settle']
failed=run('notes-failed',data,seq,controls={marker:lambda _:block.mkdir()},keep=True)
assert failed['annotation_error'] and failed['annotations']['draft'].endswith(' revised')
assert failed['transient_notice'] is None
keep=tap(failed['annotations']['dialog'][0])
kept=run('notes-keep-editing',data,[*editor,'--text',' revised',*tap(ed['annotations']['save']),'--settle',*keep],keep=True)
assert kept['annotations']['dialog'] is None and kept['annotations']['draft'].endswith(' revised')
assert kept['annotation_error'] and kept['recovery'] is None
# Existing local counter allocation above the keyboard; Save remains reachable.
save=kept['annotations']['save']
status=['--tap',f'{round(64*1236/360)},{save[1]+save[3]//2}']
retry_steps=[*editor,'--text',' revised',*tap(ed['annotations']['save']),'--settle',*keep,*status,'--settle']
reopened=run('notes-persistent-reopens',data,retry_steps)
assert reopened['annotations']['dialog']
retry=tap(reopened['annotations']['dialog'][1])
still=run('notes-retry-still-failed',data,[*retry_steps,*retry])
assert still['annotation_error'] and still['annotations']['draft'].endswith(' revised')
repair=OUT/'notes-repair'
success=run('notes-retry-saved',data,[*retry_steps,'--checkpoint',str(repair),*retry],controls={repair:lambda _:block.rmdir()})
assert success['annotation_error'] is None and success['annotation_pending'] is False
records=json.loads(manifest.read_text())['records']
assert len(records)==1
assert json.loads((data/'annotations'/(records[0]+'.json')).read_text())['note'].endswith(' revised')

# Reader-owned failure after a bookmark mutation: no Notes overlay. Test both
# the bar chip and the explicitly approved narrow-margin corner overlay.
for bars in [True,False]:
    key='bar' if bars else 'corner'
    data=fresh('annotation-'+key,bars=bars)
    menu=[*opening,'--swipe',f'{round(180*1236/360)},{round(478*1236/360)},{round(180*1236/360)},{round(330*1236/360)}','--settle']
    controls=run('bookmark-controls-'+key,data,menu)
    mark=tap(controls['menu_header']['bookmark'])
    run('bookmark-baseline-'+key,data,[*menu,*mark,*point(8,180)])
    manifest=next((data/'annotations').glob('book-*.json'));block=Path(str(manifest)+'.tmp');block.mkdir()
    seq=[*menu,*mark,*point(8,180),'--settle']
    failed=run('annotation-failed-'+key,data,seq,keep=bars)
    assert failed['annotation_error'] and failed['recovery']=='annotations'
    assert failed['transient_notice'] is None
    continued=[*seq,*point(90,450),'--settle',*point(8,180),'--settle']
    kept=run('annotation-kept-'+key,data,continued,keep=True)
    assert kept['annotation_error'] and kept['recovery'] is None and kept['annotation_save_deferred']
    hit=kept['unsaved_hit'];assert hit and hit[0]>=0 and hit[1]>=0 and hit[0]+hit[2]<=1236 and hit[1]+hit[3]<=1648
    reopened=run('annotation-status-reopens-'+key,data,[*continued,*tap(hit)])
    assert reopened['recovery']=='annotations'
    repair=OUT/('annotation-repair-'+key)
    saved=run('annotation-retry-saved-'+key,data,[*continued,*tap(hit),'--settle','--checkpoint',str(repair),*point(270,450)],controls={repair:lambda _,p=block:p.rmdir()})
    assert saved['annotation_error'] is None and saved['recovery'] is None and not saved['unsaved']

# Actual Settings transactional failure plus retained corrective action across
# acknowledgement and sleep. Two materially different font/orientation/theme cases.
for wide,literata,dark in [(False,False,False),(True,True,True)]:
    key='landscape-literata-dark' if wide else 'portrait-inter-light'
    data=fresh('settings-'+key,wide,literata,dark,more={'translate_provider':'deepl','deepl_api_key':'synthetic-private-old:fx'})
    initial=run('settings-controls-'+key,data,[],wide,screen='settings/translate')
    key_action=tap(initial['overlay']['key_action'])
    block=data/'settings.json.tmp';block.mkdir()
    seq=[*key_action,'--text','synthetic-private-new:fx','--edit','submit','--settle']
    failed=run('settings-failed-'+key,data,seq,wide,screen='settings/translate',keep=True)
    failure=failed['overlay']['save_failure'];assert failure['active'] and failure['correction']=='Retry'
    assert failed['transient_notice'] is None
    keep=tap(failure['buttons'][0]);retry=tap(failure['buttons'][1])
    kept=run('settings-kept-'+key,data,[*seq,*keep],wide,screen='settings/translate',keep=True)
    assert kept['overlay']['save_failure'] and not kept['overlay']['save_failure']['active']
    assert any(r['id']=='save_failure' for r in kept['rows'])
    slept=run('settings-sleep-cleared-'+key,data,[*seq,'--sleep','--wake'],wide,screen='settings/translate')
    assert slept['overlay']['save_failure']['correction']=='Review'
    repair=OUT/('settings-repair-'+key)
    saved=run('settings-retry-saved-'+key,data,[*seq,'--checkpoint',str(repair),*retry],wide,screen='settings/translate',controls={repair:lambda _,p=block:p.rmdir()})
    assert saved['overlay']['save_failure'] is None and saved['overlay']['editing'] is False
    assert json.loads((data/'settings.json').read_text())['deepl_api_key']=='synthetic-private-new:fx'

# Retain exactly three review sheets. Runtime raw images stay in disposable OUT.
def sheet(filename,title,names,extra=()):
    frames=[]
    for name in names:
        path,size=images[name];frames.append((name,Image.open(path).convert('RGB').resize(size,Image.Resampling.LANCZOS)))
    for label,path,size in extra:frames.append((label,Image.open(path).convert('RGB').resize(size,Image.Resampling.LANCZOS)))
    rows=[frames[i:i+2] for i in range(0,len(frames),2)]
    width=max([760]+[sum(im.width+16 for _,im in row)+16 for row in rows])
    height=58+sum(max(im.height for _,im in row)+40 for row in rows)
    canvas=Image.new('RGB',(width,height),'#ddd');draw=ImageDraw.Draw(canvas);draw.text((16,12),title,fill='black');y=50
    for row in rows:
        x=16
        for label,im in row:draw.text((x,y),label,fill='black');canvas.paste(im,(x,y+22));x+=im.width+16
        y+=max(im.height for _,im in row)+40
    canvas.save(ART/filename)
sheet('A-annotation-notes.png','I4.F-A | actual desktop binary | isolated annotation write failures',
      ['annotation-failed-bar','annotation-kept-bar','annotation-kept-corner','notes-failed','notes-keep-editing'])
sheet('B-settings-recovery.png','I4.F-A | actual desktop binary + production native owner fault fixture',
      ['settings-failed-portrait-inter-light','settings-kept-portrait-inter-light','settings-failed-landscape-literata-dark','settings-kept-landscape-literata-dark'],
      [('Indeterminate / actual Store quarantine fixture',Path('/private/tmp/i4fa-render/settings-landscape-literata-dark.png'),(480,360))])
sheet('C-priority-connectivity.png','I4.F-A | App / DrawerWorker / platform fixtures | two retained independent causes',[],
      [(f'Failure {i+1}; same owner, separate service',Path(f'/private/tmp/i4fa-render/connectivity-{i}.png'),(360,480)) for i in range(2)])
report['passed']=True
report['visual_sha256']={p.name:sha(p) for p in ART.glob('*.png')}
(ART/'runtime-receipt.json').write_text(json.dumps(report,indent=2,ensure_ascii=False)+'\n')
print(json.dumps({'passed':True,'cases':len(report['cases']),'out':str(OUT)}))
