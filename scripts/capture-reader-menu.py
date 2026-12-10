#!/usr/bin/env python3
"""I3.1 production Library/EPUB/menu evidence using the shared simulator helpers.
Four representative captures; temporary baseline/cycle images verify actual page pixels.
No fixture generation, document mutation or real library/state access.
"""
from pathlib import Path
import hashlib
import json
import shutil
import subprocess
import sim

OUT = sim.out_dir('i31-reader-menu', root=Path('/private/tmp/verso-i31/captures'), clean=True)
BOOKS = OUT / 'books'
BOOKS.mkdir()
FIXTURE = sim.FIXTURES / 'reader.epub'
shutil.copy2(FIXTURE, BOOKS / FIXTURE.name)
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
manifest = {
    'native_parent': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=sim.ROOT, text=True).strip(),
    'design_start': 'cdb75e1', 'binary_sha256': sha(sim.VERSO),
    'fixture': {'path': str(FIXTURE.relative_to(sim.ROOT)), 'sha256': sha(FIXTURE)},
    'note': 'Actual production Library/Books/crengine. Temporary isolated state only. Working-source binary, not physical acceptance. Frozen Return/numeric behavior is deferred to I3.3.',
    'cases': [],
}
from PIL import Image, ImageChops

def run(name, device, settings, steps):
    data = sim.state(OUT / 'state' / name, BOOKS, settings)
    runtime = Path('/private/tmp/verso-i31/tmp')
    runtime.mkdir(parents=True, exist_ok=True)
    png = OUT / f'{name}.png'
    sim.run(png, steps, data, BOOKS, device=device, quiet=False,
            env={'XDG_DATA_HOME': str(data / 'xdg'), 'TMPDIR': str(runtime),
                 'VERSO_CACHE': str(data / 'cache'), 'VERSO_SIM_LIGHT': 'none'})
    records = list((data / 'books').glob('*.json'))
    assert len(records) == 1, (name, records)
    record = json.loads(records[0].read_text())
    return png, data, {k: record.get(k) for k in ['position', 'page', 'progress', 'raw_progress']}

for name, device, wide, dark in [
    ('pw5-portrait', 'pw5', False, False),
    ('pw5-landscape', 'pw5', True, False),
    ('basic167-portrait', 'basic-167', False, False),
    ('pw5-dark-landscape', 'pw5', True, True),
]:
    w,h,dpi=sim.DEVICES[device]
    if wide: w,h=h,w
    s=sim.Screen(w,h,dpi)
    settings={'orientation': 'landscape' if wide else 'portrait', 'dark_mode':dark,
              'koreader_progress':False, 'drawer_tiles':['orientation','dark_mode','settings']}
    opening=[*s.open_book(),'--settle','--key','next','--settle']
    open_menu=s.tap(w/2,h/2)
    dismiss=s.tap(20,h/2 if not wide else h/2)  # Backward page-turn zone, outside menu.
    baseline,_,base_record=run(name+'-baseline',device,settings,opening)
    cycles=[*opening]
    for _ in range(6): cycles += [*open_menu,*dismiss]
    cycled,_,cycle_record=run(name+'-cycled',device,settings,cycles)
    assert ImageChops.difference(Image.open(baseline),Image.open(cycled)).getbbox() is None, name+' page changed after dismissal'
    assert base_record==cycle_record, (name,base_record,cycle_record)
    png,data,record=run(name,device,settings,[*cycles,*open_menu])
    assert record==base_record, (name,record,base_record)
    native=Image.open(png)
    # Outside the panel: actual document pixels must be identical, not reflowed.
    scale=min(w/(480 if wide else 360),h/(360 if wide else 480))
    exposed=(0,0,w-round(216*scale),h) if wide else (0,0,w,h-round(192.75*scale))
    assert ImageChops.difference(native.crop(exposed),Image.open(baseline).crop(exposed)).getbbox() is None, name+' exposed document changed'
    manifest['cases'].append({'name':name,'device':device,'width':w,'height':h,'dpi':dpi,
        'settings':settings,'steps':[*cycles,*open_menu],'state':str(data),'sha256':sha(png),
        'position':record,'six_dismissals_pixel_identical':True,'exposed_page_pixel_identical':True})
    print(name,record)

# Preserve turn buttons in the real engine path: next then prev restores page 1.
s=sim.Screen(*sim.DEVICES['pw5'])
steps=[*s.open_book(),'--settle','--key','next','--settle']
png,_,record=run('page-turn-roundtrip','pw5',{},[*steps,'--key','next','--settle','--key','prev','--settle'])
base=OUT/'pw5-portrait-baseline.png'
assert ImageChops.difference(Image.open(png),Image.open(base)).getbbox() is None
manifest['page_turn_roundtrip_pixel_identical']=True
assert sha(FIXTURE)==manifest['fixture']['sha256'] and sha(BOOKS/FIXTURE.name)==sha(FIXTURE)
manifest['source_files_sha256']={n:sha(sim.ROOT/n) for n in subprocess.check_output(['git','diff','--name-only','HEAD'],cwd=sim.ROOT,text=True).splitlines()}
manifest['source_files_sha256'].update({str(p.relative_to(sim.ROOT)):sha(p) for p in (sim.ROOT/'assets/icons').glob('reader-*.svg')})
manifest['source_files_sha256']['scripts/capture-reader-menu.py']=sha(Path(__file__))
(OUT/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
print(OUT)
