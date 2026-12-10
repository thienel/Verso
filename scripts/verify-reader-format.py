#!/usr/bin/env python3
"""I4.1 production Reader/engine/persistence checks using disposable EPUB copies.

Reuses sim.py, native gesture ownership and explicit headless checkpoint barriers.
Retains four compact review sheets; other combinations use structured receipts.
"""
import hashlib
import json
import os
from pathlib import Path
import shutil
import sys
import sim
from PIL import Image, ImageDraw, ImageChops

OUT = Path(os.environ.get('VERSO_I41_OUT', '/private/tmp/verso-i41/evidence'))
OUT.mkdir(parents=True, exist_ok=True)
BOOKS = OUT / 'books'
BOOKS.mkdir(exist_ok=True)
FIXTURE = sim.FIXTURES / 'publisher-format.epub'
shutil.copy2(FIXTURE, BOOKS / FIXTURE.name)
sha = lambda p: hashlib.sha256(Path(p).read_bytes()).hexdigest()
DOCUMENT_ONLY = '--document-formatting-only' in sys.argv
RESUME = '--resume' in sys.argv or DOCUMENT_ONLY
report = {'native_base': 'b7f821c0', 'specs_base': '18dd33a', 'binary_sha256': sha(sim.VERSO),
          'fixture_sha256': sha(FIXTURE), 'sessions': [], 'assertions': {}, 'review_sheets': []}

if RESUME and (OUT/'verification.json').exists():
    report = json.loads((OUT/'verification.json').read_text())
    assert report['binary_sha256'] == sha(sim.VERSO)

def save():
    (OUT / 'verification.json').write_text(json.dumps(report, indent=2) + '\n')

def state(name, wide=False, custom=False, fresh=False):
    # An interrupted process may already have applied part of a toggle recipe.
    # Reuse only a recorded session; replay unrecorded sessions from clean state.
    completed = any(case['name']==name for case in report['sessions'])
    if RESUME and completed and not fresh and (OUT/'state'/name/'settings.json').exists():
        return OUT/'state'/name
    values = {'orientation': 'landscape' if wide else 'portrait', 'koreader_progress': False,
              'typography': {'book_styles': False, 'alignment': 'justify' if custom else 'book',
                             'paragraphs': 'indented' if custom else 'book', 'future': {'keep': 41}},
              'future': {'keep': 'I4.1'}}
    if name=='return-rotation': values['drawer_tiles']=['orientation','dark_mode','settings']
    return sim.state(OUT / 'state' / name, BOOKS, values)

def recipe(wide=False):
    s = sim.Screen(*(1648,1236,300) if wide else (1236,1648,300))
    scale = s.w / (480 if wide else 360)
    tap = lambda x,y: s.tap(x*scale, y*scale)
    opening = [*s.open_book(), '--settle']
    text = [*opening, *tap(180,180), *s.menu_button(2)]
    fmt = [*text, *tap(*((450,212) if wide else (225,458)))]
    return s, tap, opening, text, fmt

def read(data):
    settings = json.loads((data/'settings.json').read_text())
    book_path = next((data/'books').glob('*.json'))
    book = json.loads(book_path.read_text())
    return settings, {k: book.get(k) for k in ['position','page','progress']}

def run(name, data, steps, wide=False, capture=False, checkpoints=None, codes=(0,)):
    png = OUT / f'{name}.png' if capture else Path('/dev/null')
    if RESUME and any(case['name']==name for case in report['sessions']):
        settings,record=read(data)
        print(name,'reused',flush=True)
        return png,settings,record
    sim.run(png, steps, data, BOOKS, device='pw5', checkpoints=checkpoints, codes=codes,
            log=OUT/f'{name}.log', env={'XDG_DATA_HOME':str(data/'xdg'),
            'TMPDIR':'/private/tmp/verso-i41/tmp','VERSO_CACHE':str(data/'cache'), 'VERSO_SIM_LIGHT':'none'})
    settings, record = read(data)
    report['sessions'].append({'name':name,'record':record,'typography':settings.get('typography'),
                               'steps':steps,'exit_codes':codes})
    save()
    print(name, 'passed', flush=True)
    return png, settings, record

def assert_document_after(t):
    # Neither must be active, not merely retained beneath Use book.
    assert t['paragraphs']=='indented' and t['paragraphs_none'], t
    assert t['remembered_paragraphs']=={'indent':False,'spaced':False}, t
    assert not t['book_styles'] and not t['book_margins'] and t['word_spacing']==120, t
    report['assertions']['document_after_active_neither']=True

def panel(path,wide=False):
    im=Image.open(path).convert('RGB')
    im=im.resize((480,360) if wide else (360,480),Image.Resampling.LANCZOS)
    return im.crop((192,0,480,360) if wide else (0,171,360,480))
def sheet(name,columns):
    images=[im for _,im in columns]
    out=Image.new('RGB',(sum(im.width for im in images)+16*(len(images)+1),max(im.height for im in images)+48),'#eeeeee')
    draw=ImageDraw.Draw(out);x=16
    for label,im in columns:
        draw.text((x,12),label,fill='black');out.paste(im,(x,32));x+=im.width+16
    path=OUT/name;out.save(path)
    report['review_sheets']=[item for item in report['review_sheets'] if item['path']!=name]
    report['review_sheets'].append({'path':name,'sha256':sha(path)})
if DOCUMENT_ONLY:
    # Reconcile exactly one capture; keep the validated before/UI evidence.
    assert (OUT/'verification.json').exists() and (OUT/'document-before.png').exists()
    report['sessions']=[case for case in report['sessions'] if case['name']!='document-after']
    _,tap,_,_,fmt=recipe()
    after_data=state('document-after',fresh=True)
    after,settings,_=run('document-after',after_data,[*fmt,*tap(320,274),*tap(80,305),*tap(320,358),
        *tap(325,408),*tap(325,408),*tap(8,150),'--settle'],capture=True)
    assert_document_after(settings['typography'])
    assert sha(FIXTURE)==report['fixture_sha256']==sha(BOOKS/FIXTURE.name)
    sheet('document-formatting.png',[
        ('Publisher styles / inherited',Image.open(OUT/'document-before.png').convert('RGB').resize((360,480))),
        ('Styles Off / custom Neither',Image.open(after).convert('RGB').resize((360,480)))])
    save()
    sys.exit(0)

s,tap,opening,text,fmt = recipe()
inherited,_,_ = run('inherited',state('inherited'),fmt,capture=True)
portrait,_,_ = run('custom-portrait',state('custom-portrait',custom=True),fmt,capture=True)
sw,tw,ow,txw,fw = recipe(True)
landscape,_,_ = run('custom-landscape',state('custom-landscape',True,True),fw,wide=True,capture=True)

# Real controls, including disabled hits, Neither/Both and remembered custom.
data = state('interaction')
steps = [*fmt, *tap(80,225), *tap(80,305), # inherited controls ignore taps
         *tap(320,194), *tap(80,225), # custom alignment Left
         *tap(320,274), *tap(80,305), # custom Neither
         *tap(250,305), *tap(80,305), # custom Both
         *tap(320,194), *tap(320,194),
         *tap(320,274), *tap(320,274), # inheritance restores Left / Both
         *tap(320,358), *tap(325,408), *tap(325,408), *tap(325,408),
         *tap(8,150), '--settle']
_,settings,record = run('interaction', data, steps)
t = settings['typography']
assert t['alignment']=='left' and t['remembered_alignment']=='left', t
assert t['paragraphs']=='spaced' and t['spaced_indent'], t
assert t['remembered_paragraphs']=={'indent':True,'spaced':True}, t
assert t['word_spacing']==130 and not t['book_styles'] and not t['book_margins'], t
assert settings['future']=={'keep':'I4.1'} and t['future']=={'keep':41}
_,reopened,restored = run('restart-reopen',data,opening)
assert reopened['typography']==t
assert restored==record, (restored,record)
report['assertions']['controls_memory_restart_unknown_fields']=True

# Reader settings failure/retry is an ordinary atomic replacement failure,
# introduced only in this disposable copy at a headless barrier.
failed = state('save-recovery')
fail_marker = OUT/'fail.ready'
recover_marker = OUT/'recover.ready'
for marker in [fail_marker,recover_marker]: marker.unlink(missing_ok=True)
failed_tmp = failed/'settings.json.tmp'
def block(_): failed_tmp.mkdir()
def recover(_):
    assert json.loads((failed/'settings.json').read_text())['typography']['alignment']=='book'
    failed_tmp.rmdir()
steps = [*fmt,'--checkpoint',str(fail_marker),*tap(320,194),*tap(80,225),
         '--checkpoint',str(recover_marker),*tap(325,408),*tap(8,150),'--settle']
_,recovered,_ = run('save-recovery',failed,steps,checkpoints={fail_marker:block,recover_marker:recover})
assert recovered['typography']['alignment']=='left'
assert recovered['typography']['word_spacing']==110
report['assertions']['failed_settings_retained_then_retried']=True

# Preview barriers must never persist a preview's/unpresented page position.
preview = state('preview')
barrier = OUT/'preview.ready'
initial_barrier = OUT/'preview-initial.ready'
for marker in [barrier,initial_barrier]: marker.unlink(missing_ok=True)
def initial(_):
    _,book=read(preview)
    report['assertions']['before_preview_record']=book
def inspect(_):
    settings,book=read(preview)
    report['assertions']['preview_record']=book
    assert book == report['assertions']['before_preview_record'], (book,report['assertions']['before_preview_record'])
    assert not any(k in json.loads(next((preview/'books').glob('*.json')).read_text()) for k in ['return_origin','navigation_history'])
run('preview',preview,[*fmt,'--checkpoint',str(initial_barrier),*tap(320,274),*tap(80,305),*tap(325,408),
     '--settle','--checkpoint',str(barrier),*tap(8,150),'--settle'],checkpoints={initial_barrier:initial,barrier:inspect})

# Numeric navigation creates a transient DOM origin. Reflow and rotation must
# reproject that origin exactly as reopening it with the final settings would.
return_data=state('return-rotation')
origin_marker=OUT/'return-origin.ready'
origin_marker.unlink(missing_ok=True)
origin={}
def keep_origin(_):
    book_path=next((return_data/'books').glob('*.json'))
    origin['name']=book_path.name
    origin['record']=json.loads(book_path.read_text())
    report['assertions']['return_origin_before_format']={k:origin['record'].get(k) for k in ['position','page','progress']}
# Recipe: Screen 2 -> Screen 4 -> custom Neither -> rotate -> Return.
steps=[*opening,'--key','next','--settle','--checkpoint',str(origin_marker),
       *tap(180,240),*tap(28,378),'--edit','clear','--text','4','--edit','submit','--settle',
       *s.menu_button(2,has_return=True),*tap(225,458),*tap(320,274),*tap(80,305),
       *tap(320,358),*tap(325,408),*tap(325,408),*tap(8,150),'--settle',
       *s.swipe(618,5,618,500),'--settle',*s.tap(249,262),*s.tap(512,316),'--settle',
       *tw(240,180),*tw(400,124),'--settle',*tw(8,180),'--settle']
_,rotated,returned=run('return-rotation',return_data,steps,checkpoints={origin_marker:keep_origin})
assert rotated['orientation']=='landscape',rotated['orientation']
assert rotated['typography']['paragraphs_none'] and rotated['typography']['word_spacing']==120
# Resume receipts preserve the captured origin without needing another live run.
if not origin:
    source=report['assertions']['return_origin_before_format']
    origin={'name':next((return_data/'books').glob('*.json')).name,'record':source}
reference=OUT/'state'/'return-reference'
if not (RESUME and any(case['name']=='return-reference' for case in report['sessions'])):
    sim.state(reference,BOOKS,rotated)
    (reference/'books').mkdir()
    sim.write_json(reference/'books'/origin['name'],origin['record'])
_,_,expected=run('return-reference',reference,ow,wide=True)
assert returned==expected,(returned,expected)
_,_,restart_return=run('return-rotation-restart',return_data,ow,wide=True)
assert restart_return==returned,(restart_return,returned)
report['assertions']['format_rotation_return_reprojection_restart']=True

# Meaningful publisher formatting before/after, with the sheet dismissed.
before_data=state('document-before')
base=json.loads((before_data/'settings.json').read_text());base['typography']['book_styles']=True
sim.write_json(before_data/'settings.json',base)
before,_,_=run('document-before',before_data,opening,capture=True)
after_data=state('document-after')
after,after_settings,_=run('document-after',after_data,[*fmt,*tap(320,274),*tap(80,305),*tap(320,358),
                 *tap(325,408),*tap(325,408),*tap(8,150),'--settle'],capture=True)
assert_document_after(after_settings['typography'])
assert ImageChops.difference(Image.open(before),Image.open(after)).getbbox() is not None
assert sha(FIXTURE)==report['fixture_sha256']==sha(BOOKS/FIXTURE.name)
report['assertions']['original_epub_unchanged']=True

# Existing accepted frozen captures; no React edits, browser or extra renders.
refs=sim.ROOT.parent/'Verso Reader Redesign/artifacts/global-final-resolution'
sheet('format-portrait.png',[('Frozen 03',panel(refs/'03.png')),('Native custom',panel(portrait))])
sheet('format-landscape.png',[('Frozen 10C',panel(refs/'10C.png',True)),('Native custom',panel(landscape,True))])
sheet('format-states.png',[('Native inherited',panel(inherited)),('Native custom',panel(portrait))])
sheet('document-formatting.png',[('Publisher styles / inherited',Image.open(before).convert('RGB').resize((360,480))),
                                 ('Styles Off / custom Neither',Image.open(after).convert('RGB').resize((360,480)))])
save()
