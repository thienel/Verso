#!/usr/bin/env python3
"""I3.4 production restart/recovery evidence using shared headless checkpoints.

Only copied fixtures and private state are modified. No services, device access,
new persistence owner or production failure injection. Most runs write PNG output
straight to /dev/null; at most two meaningful recovery images are retained.
"""
from pathlib import Path
import hashlib
import json
import os
import re
import shutil
import sys
import time
import sim

OUT = Path(os.environ.get('VERSO_I34_OUT', str(sim.work_dir() / 'verso-i34/evidence')))
OUT.mkdir(parents=True, exist_ok=True)
# Each state sees a single book through a private fixture folder.
EPUB = OUT / 'epub'
EPUB.mkdir(exist_ok=True)
shutil.copy2(sim.FIXTURES / 'reader.epub', EPUB / 'reader.epub')
PDF = OUT / 'pdf'
PDF.mkdir(exist_ok=True)
shutil.copy2(sim.FIXTURES / 'text.pdf', PDF / 'text.pdf')
sha = lambda p: hashlib.sha256(Path(p).read_bytes()).hexdigest()
report = {'native_base': 'bd98c37a', 'specs_base': 'c3a15d4', 'binary_sha256': sha(sim.VERSO), 'script_sha256': sha(__file__),
          'fixtures_sha256': {n: sha(sim.FIXTURES / n) for n in ['reader.epub', 'text.pdf']},
          'sessions': [], 'observations': {}, 'captures': []}
s = sim.Screen(1236, 1648, 300)
tap = lambda x, y: s.tap(x * 1236 / 360, y * 1648 / 480)
opening = [*s.open_book(), '--settle']
menu = tap(180, 240)
number = tap(28, 378)
jump = lambda n: [*number, '--edit', 'clear', '--text', str(n), '--edit', 'submit', '--settle']
close = [*tap(8, 180), *s.swipe(618, 5, 618, 500), '--settle', *s.tap(88, 70), '--settle']
stay = tap(90, 450)
retry = tap(270, 450)

def record(data):
    paths = list((data / 'books').glob('*.json'))
    assert len(paths) == 1, paths
    return paths[0], json.loads(paths[0].read_text())

def snapshot(name, data):
    _, value = record(data)
    report['observations'][name] = {k: value.get(k) for k in ['position', 'page', 'progress', 'raw_progress']}
    report['observations'][name]['typography'] = json.loads((data / 'settings.json').read_text()).get('typography')
    return value

def run(name, data, steps, controls=(), folder=EPUB, capture=None, codes=(0,)):
    pending = {}
    for key, callback in controls:
        marker = OUT / f'{name}-{key}.ready'
        marker.unlink(missing_ok=True)
        steps += ['--checkpoint', str(marker)] if key == 'end' else []
        pending[marker] = callback
    entry = {'name': name, 'step_count': len(steps), 'steps_sha256': hashlib.sha256(json.dumps(steps).encode()).hexdigest(), 'pid': None, 'verified_exit_code': codes[0]}
    callbacks = {}
    for marker, callback in pending.items():
        def wrapped(process, callback=callback):
            entry['pid'] = process.pid
            callback(process)
        callbacks[marker] = wrapped
    image = OUT / capture if capture else Path('/dev/null')
    sim.run(image, steps, data, folder, device='pw5', timeout=100, checkpoints=callbacks,
            log=OUT / f'{name}.log', codes=codes,
            env={'XDG_DATA_HOME': str(data / 'xdg'), 'TMPDIR': str(sim.work_dir() / 'verso-i34/tmp'),
                 'VERSO_CACHE': str(data / 'cache'), 'VERSO_SIM_LIGHT': 'none',
                 'VERSO_FONT_DIRS': ':'.join(map(str, [sim.ROOT / 'assets/fonts', sim.ROOT / 'assets/font-packs/serif']))})
    report['sessions'].append(entry)
    if capture:
        report['captures'].append({'path': capture, 'sha256': sha(image)})
    (OUT / 'verification.json').write_text(json.dumps(report, indent=2) + '\n')
    print(name, 'passed', flush=True)

def checkpoint(name):
    return ['--checkpoint', str(OUT / f'{name}.ready')]

settings = {'koreader_progress': False, 'drawer_tiles': ['orientation', 'dark_mode', 'settings'],
            'hide_notes': True, 'skip_hidden': True}
data = sim.state(OUT / 'workflow-state', EPUB, settings)
run('turn', data, [*opening, '--key', 'next', '--settle'], [('end', lambda p: snapshot('turn', data))])
# Raw compatibility fields are seeded into copied data only.
path, saved = record(data)
saved.update({'hide_notes': True, 'hidden_sections': [{'position': '/unresolved-preserved-section', 'level': 1}], 'future_i34_field': {'retained': True}})
path.write_text(json.dumps(saved))
old = report['observations']['turn']['position']
run('turn-restart', data, opening.copy(), [('end', lambda p: snapshot('turn-restart', data))])
assert report['observations']['turn-restart']['position'] == old
# Full production vertical slice: Library, Text, actual font inventory, rapid
# changes, final full reflow, numeric Screen jump, anchor Return, drawer close.
font = [*opening, *menu, *s.menu_button(2), *tap(90, 244), '--key', 'prev', *tap(90, 275), '--settle', *tap(8, 180)]
text = [*font, *tap(267, 352)]
for _ in range(6): text += tap(325, 408)
text += tap(267, 316)
for _ in range(3): text += tap(325, 408)
text += [*tap(8, 180), '--settle']
steps = [*text, *checkpoint('vertical-reflow'), *menu, *jump(20), *checkpoint('vertical-jump'),
         *tap(250, 401), '--settle', *checkpoint('vertical-return'), *close]
controls = [('reflow', lambda p: snapshot('reflow', data)), ('jump', lambda p: snapshot('jump', data)),
            ('return', lambda p: snapshot('return', data)), ('end', lambda p: snapshot('closed', data))]
run('vertical', data, steps, controls)
assert report['observations']['reflow']['typography']['font'] == 'Charis'
assert report['observations']['reflow']['typography']['size_pt'] == 16
assert report['observations']['reflow']['typography']['line_spacing'] == 135
assert report['observations']['jump']['page'] == 19
assert report['observations']['return']['position'] == report['observations']['reflow']['position']
run('vertical-restart', data, opening.copy(), [('end', lambda p: snapshot('vertical-restart', data))])
assert report['observations']['vertical-restart']['position'] == report['observations']['return']['position']
assert report['observations']['vertical-restart']['typography'] == report['observations']['return']['typography']
# A jump's durable anchor also survives an abrupt process death without teardown.
run('jump-kill', data, [*opening, *menu, *jump(30)], [('end', lambda p: (snapshot('jump-kill', data), p.kill()))], codes=(-9,))
run('jump-kill-restart', data, opening.copy(), [('end', lambda p: snapshot('jump-kill-restart', data))])
assert report['observations']['jump-kill-restart']['position'] == report['observations']['jump-kill']['position']
# Change typography while the process is stopped. The saved document anchor,
# rather than the old numeric Screen, determines the reopened passage.
path, value = record(data)
original_page = value['page']
original_anchor = value['position']
config = json.loads((data / 'settings.json').read_text())
config['typography']['size_pt'] = 10
(data / 'settings.json').write_text(json.dumps(config))
run('changed-pagination', data, opening.copy(), [('end', lambda p: snapshot('changed-pagination', data))])
assert report['observations']['changed-pagination']['page'] != original_page
run('changed-pagination-next', data, [*opening, '--key', 'next', '--settle'], [('end', lambda p: snapshot('changed-pagination-next', data))])
# This original fixture uses numbered paragraphs and a text-node offset. The
# old anchor must be contained by the new page start and its next page start.
key = lambda position: tuple(map(int, re.findall(r'\d+', position)))
assert key(report['observations']['changed-pagination']['position']) <= key(original_anchor) < key(report['observations']['changed-pagination-next']['position'])
report['observations']['changed-pagination-anchor-contained'] = True
# Save failures are injected only into this copied record's temporary filename.
# The authoritative prior record remains intact throughout failure and Stay.
path, before = record(data)
block = Path(str(path) + '.tmp')
captured = {}

def fail(_):
    block.mkdir()

def failed(_):
    _, saved = record(data)
    assert saved['position'] == before['position']
    report['observations']['failure-retains-authoritative-record'] = True

def repair(_):
    failed(_)
    block.rmdir()

steps = [*opening, *checkpoint('recovery-inject'), '--key', 'next', '--settle',
         *stay, '--settle', *s.swipe(618, 5, 618, 500), '--settle', *s.tap(88, 70), '--settle',
         *checkpoint('recovery-close-failed'), *stay, '--settle', *checkpoint('recovery-stay'), '--quit', '--settle',
         *checkpoint('recovery-quit-failed'), *stay, '--settle', *s.swipe(618, 5, 618, 500), '--settle',
         *s.tap(88, 70), '--settle', *retry, '--settle', *checkpoint('recovery-repair'), *retry, '--settle']
run('recovery', data, steps, [('inject', fail), ('close-failed', lambda p: (failed(p), captured.update(close=(OUT / 'recovery-close.png').read_bytes()))),
                             ('stay', lambda p: captured.update(stay=(OUT / 'recovery-close.png').read_bytes())),
                             ('quit-failed', failed), ('repair', repair), ('end', lambda p: snapshot('recovered-close', data))], capture='recovery-close.png')
(OUT / 'recovery-close.png').write_bytes(captured['close'])
(OUT / 'recovery-stay.png').write_bytes(captured['stay'])
report['captures'] = [{'path': n, 'sha256': sha(OUT / n)} for n in ['recovery-close.png', 'recovery-stay.png']]
assert report['observations']['recovered-close']['position'] != before['position']
run('recovery-restart', data, opening.copy(), [('end', lambda p: snapshot('recovery-restart', data))])
assert report['observations']['recovery-restart']['position'] == report['observations']['recovered-close']['position']
# A settings write can fail while the position writer succeeds. Retain the
# intended typography through finalization, refused close and successful Retry.
settings_block = data / 'settings.json.tmp'
old_size = json.loads((data / 'settings.json').read_text())['typography']['size_pt']
def settings_failed(_):
    assert json.loads((data / 'settings.json').read_text())['typography']['size_pt'] == old_size
    report['observations']['settings-failure-retained'] = True
def settings_repair(process):
    settings_failed(process)
    settings_block.rmdir()
run('settings-recovery', data, [*opening, *checkpoint('settings-recovery-inject'), *menu, *s.menu_button(2),
    *tap(267, 352), *tap(325, 408), *tap(325, 408), *tap(325, 408), '--settle',
    *stay, *tap(8, 180), '--settle', *s.swipe(618, 5, 618, 500), '--settle', *s.tap(88, 70), '--settle',
    *checkpoint('settings-recovery-repair'), *retry, '--settle'],
    [('inject', lambda p: settings_block.mkdir()), ('repair', settings_repair), ('end', lambda p: snapshot('settings-recovered', data))])
assert report['observations']['settings-recovered']['typography']['size_pt'] == old_size + 3
run('settings-recovery-restart', data, opening.copy(), [('end', lambda p: snapshot('settings-recovery-restart', data))])
assert report['observations']['settings-recovery-restart']['position'] == report['observations']['settings-recovered']['position']
assert report['observations']['settings-recovery-restart']['typography'] == report['observations']['settings-recovered']['typography']
# Sleep/wake keeps the page and final text settings; fixed-layout Page remains
# independent of reflowable Screen coordinates.
run('sleep-wake', data, [*opening, '--sleep', '--wake', '--settle'], [('end', lambda p: snapshot('sleep-wake', data))])
assert report['observations']['sleep-wake']['position'] == report['observations']['settings-recovery-restart']['position']
pdfdata = sim.state(OUT / 'pdf-state', PDF, settings)
run('pdf-jump', pdfdata, [*opening, *menu, *tap(70, 378), '--edit', 'clear', '--text', '2', '--edit', 'submit', '--settle'],
    [('end', lambda p: snapshot('pdf-jump', pdfdata))], folder=PDF)
run('pdf-restart', pdfdata, opening.copy(), [('end', lambda p: snapshot('pdf-restart', pdfdata))], folder=PDF)
assert report['observations']['pdf-jump']['position'] == report['observations']['pdf-restart']['position'] == 'pdf:1'
assert sha(EPUB / 'reader.epub') == report['fixtures_sha256']['reader.epub']
assert sha(PDF / 'text.pdf') == report['fixtures_sha256']['text.pdf']
_, retained = record(data)
assert retained['hide_notes'] and retained['hidden_sections'] == saved['hidden_sections']
assert retained['future_i34_field'] == {'retained': True}
assert not ({'back', 'return', 'origin', 'navigation'} & retained.keys())
report['observations']['compatibility-and-transient-return'] = True
assert len(report['captures']) == 2
report['limits'] = ['Process restart and SIGKILL on macOS are not power-loss or Kindle FUSE evidence.',
                    'Synthetic gestures are not physical touch/E-Ink acceptance.']
(OUT / 'verification.json').write_text(json.dumps(report, indent=2) + '\n')
print(OUT)
