#!/usr/bin/env python3
"""Four isolated I2.4 native review captures, reusing sim.py. No real books.
Comparison sheets require Pillow. --comparisons-only reuses the four native PNGs.
"""
from pathlib import Path
import hashlib
import json
import subprocess
import sys
import sim

COMPARISONS_ONLY = '--comparisons-only' in sys.argv
OUT = sim.out_dir('i24-pagination', root=Path.home() / '.cache/verso-redesign/captures', clean=not COMPARISONS_ONLY)
BOOKS = OUT / 'books'
BOOKS.mkdir(exist_ok=True)
CASES = [
    ('pw5-collapsed', 'pw5', {}, 'pagination-collapsed', []),
    ('pw5-expanded-landscape', 'pw5', {'orientation': 'landscape'}, 'pagination-expanded', []),
    ('basic167-keyboard-landscape', 'basic-167', {'orientation': 'landscape'}, 'pagination-keyboard', []),
    ('scribe-contents', 'scribe', {}, 'pagination-contents', ['--key', 'next']),
]
changed = subprocess.check_output(['git', 'diff', '--name-only', 'HEAD'], cwd=sim.ROOT, text=True).splitlines()
added = [str(p.relative_to(sim.ROOT)) for root in ['crates/verso/src/ui/widgets/pager'] for p in (sim.ROOT / root).glob('*.rs')]
added += ['crates/verso/src/screens/pagination.rs', 'scripts/capture-pagination.py']
added += [str(p.relative_to(sim.ROOT)) for p in (sim.ROOT / 'assets/icons').glob('pagination-*.svg')]
design = sim.ROOT.parent / 'Verso Reader Redesign'
refs = ['artifacts/global-final-resolution/26A.png', 'artifacts/global-final-resolution/26B.png']
frozen = ['src/components/UniversalPagination.tsx', 'src/components/PaginationBoard.tsx', 'src/components/PaginationMockups.tsx', 'src/components/Icons.tsx']
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
manifest = {
    'native_parent': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=sim.ROOT, text=True).strip(),
    'design_start': '37d3ae7', 'binary_sha256': sha(sim.VERSO),
    'source_files_sha256': {n: sha(sim.ROOT / n) for n in sorted(set(changed + added))},
    'frozen_sources_sha256': {n: sha(design / n) for n in frozen},
    'references_sha256': {n: sha(design / n) for n in refs},
    'note': 'Local simulator evidence, not owner or hardware acceptance. Contents uses the real production collection with generated entries. No book worker or position writes for collection paging.',
    'cases': [],
}
if COMPARISONS_ONLY:
    previous = json.loads((OUT / 'manifest.json').read_text())
    manifest['cases'] = previous['cases']
    manifest['comparison_only_reuses_native_captures'] = True
else:
    for name, device, preferences, screen, steps in CASES:
        data = sim.state(OUT / 'state' / name, BOOKS, preferences)
        runtime = data / 'runtime'
        runtime.mkdir()
        png = OUT / f'{name}.png'
        sim.run(png, steps, data=data, library=BOOKS, device=device, screen=screen,
                env={'XDG_DATA_HOME': str(data / 'xdg'), 'TMPDIR': str(runtime), 'VERSO_CACHE': str(data / 'cache')}, quiet=False)
        w, h, dpi = sim.DEVICES[device]
        if preferences.get('orientation') == 'landscape':
            w, h = h, w
        manifest['cases'].append({'name': name, 'device': device, 'width': w, 'height': h, 'dpi': dpi,
                                  'preferences': preferences, 'screen': screen, 'steps': steps,
                                  'state': str(data), 'sha256': sha(png)})
        print(png)
(OUT / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')

# Compact review artifacts: normalize only the evidence images to reference
# coordinates. Product rendering always uses the original native device pixels.
from PIL import Image, ImageDraw, ImageFont
font = ImageFont.truetype('/System/Library/Fonts/Supplemental/Arial.ttf', 13)
small = ImageFont.truetype('/System/Library/Fonts/Supplemental/Arial.ttf', 11)
review = OUT / 'review'
review.mkdir(exist_ok=True)
ref_a = Image.open(design / refs[0]).convert('RGB')
ref_b = Image.open(design / refs[1]).convert('RGB')
native = {name: Image.open(OUT / f'{name}.png').convert('RGB').resize((480, 360) if 'landscape' in name else (360, 480), Image.Resampling.LANCZOS) for name, *_ in CASES}
comparisons = []
def sheet(name, size, heading):
    im = Image.new('RGB', size, '#e8e8e8')
    ImageDraw.Draw(im).text((12, 9), heading, font=font, fill='black')
    return im

def save(name, im, note):
    path = review / f'{name}.png'
    im.save(path)
    comparisons.append({'file': path.name, 'sha256': sha(path), 'note': note})

im = sheet('collapsed', (880, 620), '26A frozen reference / PW5 native (normalized to 360 px)')
draw = ImageDraw.Draw(im)
draw.text((150, 34), 'Frozen 26A', font=small, fill='black')
draw.text((510, 34), 'Native', font=small, fill='black')
for i, (ref_row, native_row, label) in enumerate([(0,0,'Hidden'),(1,1,'Two dots'),(2,2,'Three dots'),(3,3,'12 / 68'),(4,4,'999 / 999'),(5,5,'1000 / 1200'),(7,6,'Unknown / no next')]):
    y = 54 + i * 52
    draw.text((12, y + 16), label, font=small, fill='black')
    im.paste(ref_a.crop((137, 50 + ref_row * 56, 497, 94 + ref_row * 56)), (150, y))
    im.paste(native['pw5-collapsed'].crop((0, native_row * 44, 360, native_row * 44 + 44)), (510, y))
draw.text((12, 429), 'Native shared variants below; complete Home/Library adoption remains I4.', font=small, fill='black')
for i, label in enumerate(['Compact (64 px)', 'Centered empty shelf', 'Passive numeric']):
    y = 451 + i * 50
    draw.text((12, y+14), label, font=small, fill='black')
    im.paste(native['pw5-collapsed'].crop((0, (7+i)*44, 360, (8+i)*44)), (510, y))
save('collapsed-comparison', im, 'Final 26A strips compared at equal logical scale; native labels are review fixture metadata. Normal trailing chevron centers are 336 logical px in this footer host.')

im = sheet('expanded', (1120, 385), '26B frozen bars / PW5 landscape native - equal logical scale')
draw = ImageDraw.Draw(im)
draw.text((145, 35), 'Frozen 26B', font=small, fill='black')
draw.text((635, 35), 'Native', font=small, fill='black')
for i, (label, ref_crop, native_crop) in enumerate([
    ('Level 1 / 480', (1,133,481,226), (0,19,480,112)),
    ('Level 3 / 288', (901,133,1189,226), (192,131,480,224)),
    ('UP01 / parent', (1,338,481,431), (0,243,480,336)),
]):
    y=56+i*105
    draw.text((12,y+40),label,font=small,fill='black')
    im.paste(ref_b.crop(ref_crop),(145,y))
    im.paste(native['pw5-expanded-landscape'].crop(native_crop),(635,y))
save('expanded-comparison',im,'Direct 26B.2, 26B.10 and UP01 bar crops. Existing collection geometry is not resized by the shared widget.')

im=sheet('entry',(530,540),'UP02 exact values / Basic167 landscape numeric entry')
draw=ImageDraw.Draw(im)
draw.text((12,36),'Frozen UP02: 360 px Level 3 bar; native: 480 px Level 1 bar.',font=small,fill='black')
im.paste(ref_b.crop((511,338,871,431)),(12,58))
draw.text((12,162),'Native bar and keyboard (no font shrinking, actual bound 1200)',font=small,fill='black')
im.paste(native['basic167-keyboard-landscape'].crop((0,65,480,360)),(12,186))
draw.text((12,500),'Different widths select approved levels; this is not a pixel-identity claim.',font=small,fill='black')
save('entry-comparison',im,'Final UP02 reference and native four-digit field/total/keyboard. Both preserve every digit; landscape width selects Level 1.')

im=sheet('contents',(760,540),'Real Contents / Scribe - collection page 2 of 9 after a page key')
im.paste(native['scribe-contents'],(12,42))
draw=ImageDraw.Draw(im)
draw.text((390,50),'Existing production Contents host',font=font,fill='black')
for j,line in enumerate(['Chapter 15-28 are now displayed.', 'Book position remains p. 1 / 120.', 'Collection paging does not jump the book.', 'Whole rows reserve the shared footer.', 'Full Contents redesign remains I4.3.', '', 'Shared 26A numeric geometry reference:']):
    draw.text((390,85+j*22),line,font=small,fill='black')
im.paste(ref_a.crop((137,218,497,262)),(390,253))
save('contents-integration',im,'Actual in-memory Contents navigation, generated TOC only. 26A reference applies to the shared footer, not the legacy screen body.')
manifest['comparisons']=comparisons
(OUT / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
