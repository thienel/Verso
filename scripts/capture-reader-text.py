#!/usr/bin/env python3
"""I3.2 production Library/Reader/reflow evidence; isolated native state only.
Uses existing real EPUB and installed font files through the supported inventory.
No showcase screens, invented font families, device writes or network services.
"""
from pathlib import Path
import hashlib
import json
import shutil
import subprocess
import sys
import sim
from PIL import Image, ImageChops

RESUME = '--resume' in sys.argv
OUT = sim.out_dir('reader-text', root=sim.work_dir() / 'verso-i32/captures', clean=not RESUME)
BOOKS = OUT / 'books'
BOOKS.mkdir(exist_ok=True)
FIXTURE = sim.FIXTURES / 'reader.epub'
shutil.copy2(FIXTURE, BOOKS / FIXTURE.name)
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
FONT_DIRS = [sim.ROOT / 'assets/fonts', sim.ROOT / 'assets/font-packs/serif']
manifest = {'native_base': '0297af51', 'border_checkpoint': 'd295359d', 'design_base': '1b19677',
    'binary_sha256': sha(sim.VERSO), 'fixture_sha256': sha(FIXTURE),
    'font_dirs': [str(p) for p in FONT_DIRS], 'cases': [],
    'note': 'Actual production Library/Books/Reader/verso-book/crengine. Real locally available optional serif pack files; original files unchanged. Not physical or I3.4 acceptance.'}

def run(name, device, wide, steps, dark=False):
    data = OUT / 'state' / name
    png = OUT / (name + '.png')
    reused = RESUME and name != 'text-rotated' and png.exists() and (data / 'settings.json').exists()
    if not reused:
        data = sim.state(OUT / 'state' / name, BOOKS,
            {'orientation': 'landscape' if wide else 'portrait', 'dark_mode': dark,
             'koreader_progress': False, 'drawer_tiles': ['orientation', 'dark_mode', 'settings']})
        png = OUT / (name + '.png')
        sim.run(png, steps, data, BOOKS, device=device,
            env={'XDG_DATA_HOME': str(data / 'xdg'), 'TMPDIR': str(sim.work_dir() / 'verso-i32/tmp'),
                 'VERSO_CACHE': str(data / 'cache'), 'VERSO_SIM_LIGHT': 'none',
                 'VERSO_FONT_DIRS': ':'.join(map(str, FONT_DIRS))})
    records = list((data / 'books').glob('*.json'))
    assert len(records) == 1
    record = json.loads(records[0].read_text())
    settings = json.loads((data / 'settings.json').read_text())
    manifest['cases'].append({'name': name, 'device': device, 'landscape': wide, 'dark': dark,
        'steps': steps, 'reused_verified_scene': reused, 'sha256': sha(png), 'state': str(data), 'position': {k: record.get(k) for k in ['position', 'page', 'progress']},
        'typography': settings.get('typography')})
    return png, record, settings

def recipe(device='pw5', wide=False):
    w,h,dpi = sim.DEVICES[device]
    if wide: w,h = h,w
    s = sim.Screen(w,h,dpi)
    scale = min(w/(480 if wide else 360), h/(360 if wide else 480))
    tap = lambda x,y: s.tap(x*scale,y*scale)
    opening = [*s.open_book(), '--settle', '--key', 'next', '--settle']
    text = [*opening, *s.tap(w/2,h/2), *s.menu_button(2)]
    coords = {'size': (300,270) if wide else (267,352),
        'spacing': (300,234) if wide else (267,316),
        'plus': (445,327) if wide else (325,408),
        'font': (280,31) if wide else (90,244),
        'row0': (280,60) if wide else (90,275),
        'outside': (8,180)}
    return s, tap, opening, text, coords

# Representative Text in both orientations plus the small profile and inversion.
for name,device,wide,dark in [('text-portrait','pw5',False,False),
    ('text-landscape','pw5',True,False), ('text-basic167','basic-167',False,False),
    ('text-dark-landscape','pw5',True,True)]:
    s,tap,opening,text,c = recipe(device,wide)
    run(name,device,wide,[*text,*tap(*c['size'])],dark)

s,tap,opening,text,c = recipe()
before,base,_ = run('reflow-before','pw5',False,opening)
font_session = [*text,*tap(*c['font'])]
run('font-picker','pw5',False,font_session)
# Opens on Literata's real page (2/2). Previous reaches the actual Charis row.
font_change = [*font_session,'--key','prev',*tap(*c['row0']), '--settle', *tap(*c['outside'])]
font_png,_,font_settings = run('reflow-font-only','pw5',False,[*font_change,*tap(*c['outside']),'--settle'])
assert font_settings['typography']['font'] == 'Charis'
size_steps = [*text,*tap(*c['size'])]
for _ in range(6): size_steps += tap(*c['plus'])
size_png,_,size_settings = run('reflow-size-only','pw5',False,[*size_steps,*tap(*c['outside']),'--settle'])
assert size_settings['typography']['size_pt'] == 16
spacing_steps = [*text,*tap(*c['spacing'])]
for _ in range(3): spacing_steps += tap(*c['plus'])
spacing_png,_,spacing_settings = run('reflow-spacing-only','pw5',False,[*spacing_steps,*tap(*c['outside']),'--settle'])
assert spacing_settings['typography']['line_spacing'] == 135
# Consecutive changes, existing debounce/worker coalescing, then one final layout.
rapid = [*font_change,*tap(*c['size'])]
for _ in range(6): rapid += tap(*c['plus'])
rapid += tap(*c['spacing'])
for _ in range(3): rapid += tap(*c['plus'])
after,after_record,settings = run('reflow-after','pw5',False,[*rapid,*tap(*c['outside']),'--settle'])
assert settings['typography']['font'] == 'Charis'
assert settings['typography']['size_pt'] == 16
assert settings['typography']['line_spacing'] == 135
for png in [font_png,size_png,spacing_png,after]:
    assert ImageChops.difference(Image.open(before),Image.open(png)).getbbox() is not None
# Picker dismissal preserves the parent's selected control and exact composition.
parent = [*text,*tap(*c['size'])]
p0,_,_ = run('parent-before-child','pw5',False,parent)
p1,_,_ = run('parent-restored','pw5',False,[*parent,*tap(*c['font']),*tap(*c['outside'])])
assert ImageChops.difference(Image.open(p0),Image.open(p1)).getbbox() is None
# Existing Top Drawer policy permits opening from plain reading/menu only.
# Dismiss Text, rotate through production App/Books, and reopen the Text tool.
rotated,_,rotated_settings = run('text-rotated','pw5',False,[*parent,*tap(*c['outside']),
    *s.swipe(618,5,618,500),'--settle',*s.tap(249,262),*s.tap(512,316),'--settle',
    *sim.Screen(1648,1236,300).tap(824,618),*sim.Screen(1648,1236,300).menu_button(2)])
assert Image.open(rotated).size == (1648,1236)
assert rotated_settings['orientation'] == 'landscape'
# Menu border intersections on the final source, both polarities.
for dark in [False,True]:
    s,tap,opening,text,c = recipe(wide=True)
    run('menu-border-'+('dark' if dark else 'light'),'pw5',True,[*opening,*s.tap(824,618)],dark)
manifest['checks']={'font_size_spacing_each_change_document_pixels':True,
    'rapid_final_settings':settings['typography'], 'parent_restoration_pixel_identical':True,
    'production_rotation_landscape':True,
    'anchor_note':'Worker tests establish exact DOM-anchor containment. Final saved position is the new page start, which may precede the pinned DOM position; screen page numbers are not anchors.'}
manifest['source_files_sha256']={n:sha(sim.ROOT/n) for n in subprocess.check_output(['git','diff','--name-only','0297af51'],cwd=sim.ROOT,text=True).splitlines()}
manifest['source_files_sha256']['crates/verso/src/screens/text_sheet/reader.rs']=sha(sim.ROOT/'crates/verso/src/screens/text_sheet/reader.rs')
manifest['source_files_sha256']['scripts/capture-reader-text.py']=sha(Path(__file__))
(OUT/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
assert sha(FIXTURE)==sha(BOOKS/FIXTURE.name)
print(OUT)
