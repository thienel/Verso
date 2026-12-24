#!/usr/bin/env python3
"""I3.3 evidence through the real Library/Reader/worker, with isolated copied books."""
from pathlib import Path
import hashlib
import json
import shutil
import subprocess
import sim

OUT = sim.out_dir('reader-navigation', root=sim.work_dir() / 'verso-i33/captures', clean=True)
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
manifest = {'native_base': 'af3588e3', 'design_base': '4ffd102',
    'binary_sha256': sha(sim.VERSO), 'cases': [],
    'note': 'Production Library/Books/Reader/verso-book with real EPUB/PDF files. Synthetic touch/keyboard events in the headless desktop simulator; no Kindle or I3.4 acceptance.'}

changed = subprocess.check_output(['git','diff','--name-only','af3588e3'],cwd=sim.ROOT,text=True).splitlines()
source_paths = {sim.ROOT / n for n in changed if n.endswith(('.rs','.py'))}
source_paths.update(sim.ROOT.glob('crates/verso/src/screens/reader*/**/*.rs'))
source_paths.update([sim.ROOT/'crates/verso/src/screens/reader_menu.rs',
                     sim.ROOT/'scripts/capture-reader-navigation.py'])
manifest['source_files_sha256'] = {str(p.relative_to(sim.ROOT)): sha(p) for p in sorted(source_paths)}

def run(name, fixture, steps, wide=False, book=False):
    folder = OUT / 'books' / name
    folder.mkdir(parents=True)
    original = sim.FIXTURES / fixture
    shutil.copy2(original, folder / fixture)
    data = sim.state(OUT / 'state' / name, folder,
        {'orientation': 'landscape' if wide else 'portrait', 'page_numbers': 'book' if book else 'screen',
         'koreader_progress': False, 'drawer_tiles': ['orientation', 'dark_mode', 'settings'],
         'hide_notes': True, 'skip_hidden': True})
    png = OUT / (name + '.png')
    sim.run(png, steps, data, folder, device='pw5',
        env={'XDG_DATA_HOME': str(data / 'xdg'), 'TMPDIR': str(sim.work_dir() / 'verso-i33/tmp'),
             'VERSO_CACHE': str(data / 'cache'), 'VERSO_SIM_LIGHT': 'none'})
    records = list((data / 'books').glob('*.json'))
    assert len(records) == 1, (name, records)
    record = json.loads(records[0].read_text())
    assert sha(original) == sha(folder / fixture)
    manifest['cases'].append({'name': name, 'fixture': fixture, 'fixture_sha256': sha(original),
        'landscape': wide, 'book_mode': book, 'steps': steps, 'sha256': sha(png),
        'state': str(data), 'presented': {k: record.get(k) for k in ['position','page','progress','raw_progress']}})
    (OUT / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(name, manifest['cases'][-1]['presented'], flush=True)
    return record

s = sim.Screen(1236,1648,300)
tap = lambda x,y: s.tap(x*1236/360,y*1648/480)
opening = [*s.open_book(),'--settle','--key','next','--settle']
menu = [*opening,*tap(180,240)]
number = tap(28,378)
jump = lambda n: [*number, '--edit','clear','--text',str(n),'--edit','submit','--settle']
baseline = run('reading-before','reader.epub',opening)
run('menu-no-return','reader.epub',menu)
run('numeric-entry','reader.epub',[*menu,*number,'--edit','clear','--text','20'])
after = run('menu-return','reader.epub',[*menu,*jump(20)])
assert after['page'] == 19
run('numeric-last-page','reader.epub',[*menu,*jump(42)])
run('chapter-next','reader.epub',[*menu,*tap(336,408),'--settle'])
run('numeric-invalid','reader.epub',[*menu,*number,'--edit','clear','--text','0','--edit','submit'])
returned = run('return-presented','reader.epub',[*menu,*jump(20),*tap(250,401),'--settle'])
assert returned['position'] == baseline['position']
run('clear-return','reader.epub',[*menu,*jump(20),*tap(330,401)])
run('rapid-slider','reader.epub',[*menu,*tap(300,408),*tap(100,408),*tap(230,408),'--settle'])
run('keyboard-dismissed','reader.epub',[*menu,*number,*tap(8,100)])
text = [*menu,*jump(20),*s.menu_button(2,has_return=True),*tap(267,352)]
for _ in range(6): text += tap(325,408)
reflow = [*text,*tap(8,180),'--settle',*tap(180,240)]
run('return-reflow','reader.epub',reflow)
run('return-after-reflow','reader.epub',[*reflow,*tap(250,401),'--settle'])
rotated = [*menu,*jump(20),*s.swipe(618,5,618,500),'--settle',*s.tap(249,262),*s.tap(512,316),'--settle']
land = sim.Screen(1648,1236,300)
run('return-rotated','reader.epub',[*rotated,*land.tap(824,618)])
run('return-after-rotation','reader.epub',[*rotated,*land.tap(824,618),*land.tap(410*1648/480,124*1236/360),'--settle'])
sl = lambda x,y: land.tap(x*1648/480,y*1236/360)
run('menu-landscape-no-return','reader.epub',[*land.open_book(),'--settle',*sl(240,180)],wide=True)
# Existing publisher labels (Roman and numeric) plus the independent range/long fixture.
for name,fixture,page in [('publisher-roman','page-list.epub',2), ('range-label','navigation-labels.epub',4),
                          ('long-label','navigation-labels.epub',7)]:
    # Book's numeric row is separate; its Screen target begins after the explicit prefix.
    run(name,fixture,[*menu,*tap(80,378),'--edit','clear','--text',str(page),
        '--edit','submit','--settle'],book=True)
run('missing-book-label','reader.epub',menu,book=True)
run('fixed-pdf','text.pdf',[*s.open_book(),'--settle',*tap(180,240),*tap(70,378),
    '--edit','clear','--text','2','--edit','submit','--settle'])
# Existing metadata is retained even through real Library reopen/turn/presentation saves.
run('retained-exclusions','reader.epub',menu)
case = manifest['cases'][-1]
data = Path(case['state'])
record_file = next((data / 'books').glob('*.json'))
record = json.loads(record_file.read_text())
section = {'position': '/unresolved-preserved-section', 'level': 1}
record.update({'hide_notes': True, 'hidden_sections': [section], 'future_i33_field': {'retained': True}})
record_file.write_text(json.dumps(record))
folder = OUT / 'books' / 'retained-exclusions'
sim.run(OUT / 'retained-exclusions.png', menu, data, folder, device='pw5',
    env={'XDG_DATA_HOME': str(data / 'xdg'), 'TMPDIR': str(sim.work_dir() / 'verso-i33/tmp'),
         'VERSO_CACHE': str(data / 'cache'), 'VERSO_SIM_LIGHT': 'none'})
after = json.loads(record_file.read_text())
assert after['hide_notes'] is True and after['hidden_sections'] == [section]
assert after['future_i33_field'] == {'retained': True}
case['sha256'] = sha(OUT / 'retained-exclusions.png')
case['presented'] = {k: after.get(k) for k in ['position','page','progress','raw_progress']}
case['retained_exclusion_metadata'] = True
manifest['retained_exclusion_preferences_and_unknown_field'] = True
(OUT / 'manifest.json').write_text(json.dumps(manifest, indent=2)+'\n')
print(OUT)
