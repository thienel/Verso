#!/usr/bin/env python3
"""I4.10.A: production Setup with disposable storage, native PPW5 renders only."""
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
from PIL import Image, ImageDraw
import sim

OUT = Path(tempfile.mkdtemp(prefix='verso-i410a-', dir='/private/tmp'))
ART = sim.ROOT.parent / 'Verso Reader Redesign/artifacts/i410a'
ART.mkdir(parents=True, exist_ok=True)
STORAGE = OUT / 'storage'
LIB = sim.books(STORAGE / 'Books', 'reader.epub', 'library2.epub')
KO = STORAGE / 'koreader'
KO.mkdir()
(STORAGE / 'verso-redesign/books').mkdir(parents=True)
EMPTY = OUT / 'empty'
EMPTY.mkdir()
FONT = sim.ROOT / 'assets/fonts/Literata-Regular.ttf'
receipts = []
captures = {False: [], True: []}


def tap(x, y):
    return sim.tap((round(x * 1236 / 360), round(y * 1236 / 360)))


def journey(page, wide):
    w, h = (480, 360) if wide else (360, 480)
    steps = []
    if page:
        steps += tap(w / 2, h - 89) + ['--settle']
    for _ in range(page - 1):
        steps += tap(w - 66, h - 32) + ['--settle']
    return steps


def run(name, page=0, wide=False, roots=None, koreader=False, settings=None, fail=False, steps=None, keep=True, state=None, screen=None, checkpoints=None):
    roots = [LIB] if roots is None else roots
    data = state or sim.state(OUT / name, roots, {'setup_done': False, 'orientation': 'landscape' if wide else 'portrait', **(settings or {})})
    if fail:
        (data / 'settings.json.tmp').mkdir(exist_ok=True)
    png = OUT / (name + '.png')
    env = {'VERSO_CACHE': str(OUT / 'cache'), 'VERSO_TMP': str(OUT / 'runtime'), 'XDG_DATA_HOME': str(OUT / 'xdg'), 'VERSO_STORAGE': str(STORAGE), 'VERSO_KOREADER': str(KO if koreader else OUT / 'no-koreader')}
    seq = journey(page, wide) if steps is None else steps
    sim.run(png, [*seq, '--settle'], data, device='pw5', env=env, log=OUT / (name + '.log'), screen=screen, checkpoints=checkpoints)
    observed = json.loads(png.with_suffix('.state.json').read_text())
    saved = json.loads((data / 'settings.json').read_text())
    receipts.append({'name': name, 'orientation': 'landscape' if wide else 'portrait', 'steps': seq, 'screen': observed.get('screen'), 'settings_page': observed.get('id'),
                     'settings': {k: saved.get(k) for k in ('setup_done', 'library_folders', 'tap_zones', 'bookmark_corner', 'check_updates')},
                     'png_sha256': hashlib.sha256(png.read_bytes()).hexdigest()})
    if page and not screen and not (steps and 'completion' in name.lower()):
        assert observed['screen'] == 'SetupScreen', name
    if keep:
        captures[wide].append((name, png))
    print(name, flush=True)
    return data, saved


for wide in (False, True):
    suffix = 'landscape' if wide else 'portrait'
    for page, title in enumerate(('Welcome', 'Library', 'Turning pages', 'Your page', 'Ready')):
        run(f'{title} - {suffix}', page, wide, roots=[EMPTY] if page == 4 else None)
    run(f'From KOReader - {suffix}', 4, wide, koreader=True)
    run(f'Unavailable long saved path - {suffix}', 1, wide, roots=[STORAGE / ('Disconnected long library folder ' * 3).strip()])
    w, h = (480, 360) if wide else (360, 480)
    seq = journey(4, wide) + tap(w - 80, h - 32)
    data, saved = run(f'Completion Retry - {suffix}', 4, wide, fail=True, steps=seq)
    assert saved['setup_done'] is False
    (data / 'settings.json.tmp').rmdir()
    # A process restart starts Welcome with saved settings; finishing the next run is durable.
    _, saved = run(f'Retry after restart - {suffix}', wide=wide, steps=tap(w / 2, h - 44), state=data, keep=False)
    assert saved['setup_done'] is True
    data, saved = run(f'Normal completion - {suffix}', 4, wide, steps=seq, keep=False)
    assert saved['setup_done'] is True
    run(f'Configured startup - {suffix}', wide=wide, settings={'setup_done': True, 'tap_zones': 'mirrored', 'bookmark_corner': False}, keep=False)
    run(f'Literata page - {suffix}', 3, wide, settings={'ui_font': {'name': 'Literata', 'file': str(FONT)}})
    origin, _ = run(f'Reentry origin - {suffix}', wide=wide, settings={'setup_done': True, 'bookmark_corner': False}, screen='settings/help', keep=False)
    before = json.loads((origin / 'settings.json').read_text())
    state = json.loads((OUT / f'Reentry origin - {suffix}.state.json').read_text())
    row = next(r['rect'] for r in state['rows'] if r['id'] == 'setup')
    entry = ['--tap', f"{row['x']+row['w']//2},{row['y']+row['h']//2}", '--settle']
    run(f'Reentry Welcome - {suffix}', wide=wide, state=origin, screen='settings/help', steps=entry, keep=False)
    run(f'Reentry return - {suffix}', wide=wide, state=origin, screen='settings/help', steps=entry+tap(w/2,h-44), keep=False)
    after = json.loads((origin / 'settings.json').read_text())
    observed = json.loads((OUT / f'Reentry return - {suffix}.state.json').read_text())
    assert observed.get('id') == 'help' and after == before
    child_steps = journey(3, wide) + tap(280 if wide else 100, 112 if wide else 276) + ['--settle'] + tap(250 if wide else 100, 122 if wide else 231)
    child_data, _ = run(f'Shared Bar content child - {suffix}', wide=wide, steps=child_steps, keep=False)
    assert json.loads((child_data / 'settings.json').read_text())['page_layout']['top']['on'] is True
    marker = OUT / f'retry-{suffix}.checkpoint'
    retry_data = sim.state(OUT / f'same-session-retry-{suffix}', [LIB], {'setup_done': False, 'orientation': 'landscape' if wide else 'portrait'})
    blocked = retry_data / 'settings.json.tmp'
    blocked.mkdir()
    sequence = seq + ['--checkpoint', str(marker)] + tap(w-80,h-32)
    _, saved = run(f'Same-session Retry - {suffix}', wide=wide, state=retry_data, steps=sequence, keep=False, checkpoints={marker: lambda process, blocked=blocked: blocked.rmdir()})
    assert saved['setup_done'] is True


# These are two review sheets; full-size transient captures/configs stay outside repositories.
for wide, scenes in captures.items():
    sw, sh = (480, 360) if wide else (360, 480)
    cols = 3
    rows = (len(scenes) + cols - 1) // cols
    sheet = Image.new('RGB', (cols * (sw + 16) + 16, rows * (sh + 42) + 40), '#ddd')
    draw = ImageDraw.Draw(sheet)
    draw.text((16, 10), 'Native PPW5 simulator / actual fonts / isolated synthetic storage', fill='black')
    for i, (name, path) in enumerate(scenes):
        x, y = 16 + (i % cols) * (sw + 16), 40 + (i // cols) * (sh + 42)
        draw.text((x, y), name, fill='black')
        sheet.paste(Image.open(path).convert('RGB').resize((sw, sh), Image.Resampling.LANCZOS), (x, y + 20))
    sheet.save(ART / ('landscape.png' if wide else 'portrait.png'))

receipt = {'scope': 'Local desktop production owners; not physical, live-provider or release acceptance.',
           'original': '141e247a', 'native_D': 'cbfcb0d3', 'specifications_D': 'c6fbbfe',
           'native_acceptance': '3f6ea8e3', 'specifications_acceptance': 'f645cb4',
           'binary_sha256': hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),
           'working_diff_sha256': hashlib.sha256(subprocess.check_output(['git', 'diff'], cwd=sim.ROOT)).hexdigest(),
           'transient_fixture_root': str(OUT), 'scenarios': receipts}
(ART / 'behavior.json').write_text(json.dumps(receipt, indent=2) + '\n')
print(OUT)
