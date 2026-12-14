#!/usr/bin/env python3
"""Focused R01 production captures; reuse A's committed before sheets and sim.py."""
from pathlib import Path
import hashlib
import json
import tempfile
from PIL import Image, ImageDraw
import sim

OUT = Path(tempfile.mkdtemp(prefix='verso-i410ar01-',dir='/private/tmp'))
ART = sim.ROOT.parent/'Verso Reader Redesign/artifacts/i410ar01'
ART.mkdir(parents=True,exist_ok=True)
A = sim.ROOT.parent/'Verso Reader Redesign/artifacts/i410a'
LIB = sim.books(OUT/'storage/Books','reader.epub','library2.epub')
KO = OUT/'koreader'; KO.mkdir()
(OUT/'storage/verso-redesign/books').mkdir(parents=True)
cases=[]

def tap(x,y): return sim.tap((round(x*1236/360),round(y*1236/360)))
def journey(page,wide):
    w,h=(480,360) if wide else (360,480)
    return ([] if not page else tap(w/2,h-89)+['--settle']) + (tap(w-66,h-32)+['--settle'])*max(0,page-1)
def run(name,wide=False,steps=None,page=4,koreader=False,fail=False,checkpoints=None):
    data=sim.state(OUT/name,[LIB],{'setup_done':False,'orientation':'landscape' if wide else 'portrait'})
    if fail: (data/'settings.json.tmp').mkdir()
    png=OUT/(name+'.png')
    seq=journey(page,wide) if steps is None else steps
    env={'VERSO_STORAGE':str(OUT/'storage'),'VERSO_KOREADER':str(KO if koreader else OUT/'no-koreader'),
         'VERSO_CACHE':str(OUT/'cache'),'VERSO_TMP':str(OUT/'runtime'),'XDG_DATA_HOME':str(OUT/'xdg')}
    sim.run(png,[*seq,'--settle'],data,device='pw5',env=env,checkpoints=checkpoints,log=OUT/(name+'.log'))
    saved=json.loads((data/'settings.json').read_text())
    state=json.loads(png.with_suffix('.state.json').read_text())
    cases.append({'name':name,'steps':seq,'screen':state['screen'],'setup_done':saved['setup_done'],
                  'png_sha256':hashlib.sha256(png.read_bytes()).hexdigest()})
    print(name,flush=True)
    return png,saved,state

after={}
for wide in [False,True]:
    tag='landscape' if wide else 'portrait'; w,h=(480,360) if wide else (360,480)
    after['ready-'+tag],_,_=run('ready-'+tag,wide)
    seq=journey(4,wide)+tap(w-80,h-32)
    after['recovery-'+tag],saved,state=run('recovery-'+tag,wide,seq,fail=True)
    assert saved['setup_done'] is False and state['screen']=='SetupScreen'
    _,saved,_=run('recovery-owns-controls-'+tag,wide,seq+tap(w-33,h-100),fail=True)
    assert saved['setup_done'] is False and saved.get('check_updates') is None
    _,saved,_=run('back-to-setup-'+tag,wide,seq+tap((w-40)/4+16,h-30),fail=True)
    assert saved['setup_done'] is False
    # Remove only the synthetic write blocker at a headless barrier, then retry.
    marker=OUT/('retry-'+tag+'.checkpoint')
    blocked=OUT/('retry-'+tag)/'settings.json.tmp'
    _,saved,state=run('retry-'+tag,wide,seq+['--checkpoint',str(marker)]+tap(w-80,h-30),fail=True,
                       checkpoints={marker:lambda process,p=blocked:p.rmdir()})
    assert saved['setup_done'] is True and state['screen']!='SetupScreen'
after['koreader-landscape'],_,_=run('koreader-landscape',True,page=4,koreader=True)

# A before frames come from its immutable, normalized native contact sheets.
baseline=json.loads((A/'verification.json').read_text())
before={}
for wide in [False,True]:
    tag='landscape' if wide else 'portrait'; sw,sh=(480,360) if wide else (360,480)
    path=A/(tag+'.png')
    assert hashlib.sha256(path.read_bytes()).hexdigest()==baseline['artifacts_sha256'][path.name]
    source=Image.open(path).convert('RGB')
    for key,index in [('ready-'+tag,7),('recovery-'+tag,7)]+([('koreader-landscape',5)] if wide else []):
        x=16+(index%3)*(sw+16); y=60+(index//3)*(sh+42)
        before[key]=source.crop((x,y,x+sw,y+sh))

rows=[]
for key,label in [('ready-portrait','Ready guidance / portrait (before: crop of A failure frame)'),
                  ('ready-landscape','Ready guidance / landscape (before: crop of A failure frame)'),
                  ('recovery-portrait','Completion failure / portrait'),('recovery-landscape','Completion failure / landscape'),
                  ('koreader-landscape','From KOReader / landscape, empty result')]:
    wide='landscape' in key; size=(480,360) if wide else (360,480)
    left=before[key]; right=Image.open(after[key]).convert('RGB').resize(size,Image.Resampling.LANCZOS)
    if key.startswith('ready-'):
        crop=(0,50,480,225) if wide else (0,80,360,330)
        left=left.crop(crop);right=right.crop(crop)
    rows.append((label,left,right))
height=70+sum(l.height+44 for _,l,_ in rows)
sheet=Image.new('RGB',(1016,height),'#ddd');draw=ImageDraw.Draw(sheet)
draw.text((16,12),'I4.10.A-R01 / native PPW5 / actual fonts / isolated fixtures',fill='black')
draw.text((16,34),'Before: A 91e9e6f4 / committed c015a64 evidence',fill='black')
draw.text((520,34),'After: R01 production binary',fill='black')
y=64
for label,left,right in rows:
    draw.text((16,y),label,fill='black');sheet.paste(left,(16,y+22));sheet.paste(right,(520,y+22));y+=left.height+44
sheet.save(ART/'before-after.png')
receipt={'baseline_native':'91e9e6f4','baseline_specifications':'c015a64','binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),
         'fixture_root':str(OUT),'cases':cases,'before_sources':baseline['artifacts_sha256'],
         'before_frame_indices':{'completion_failure':7,'koreader_landscape':5},
         'before_ready':'Cropped from A completion-failure frame; crop excludes transient toast to compare actual guidance.',
         'capture_sha256':hashlib.sha256((ART/'before-after.png').read_bytes()).hexdigest(),
         'scope':'Production desktop native renders; no physical/original data access, no full feedback audit.'}
(ART/'verification.json').write_text(json.dumps(receipt,indent=2)+'\n')
print(OUT)
