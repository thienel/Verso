#!/usr/bin/env python3
"""I2.2-R canonical native hosts, using shared isolated simulator helpers.
Build with cargo build --locked -p verso first. No device or real state access.
"""
from pathlib import Path
import hashlib
import json
import subprocess
import sim

OUT = sim.out_dir('i22r-controls', root=Path.home() / '.cache/verso-redesign/captures', clean=True)
BOOKS = OUT / 'books'
BOOKS.mkdir(exist_ok=True)
cases = [
    ('pw5-text-portrait', 'pw5', {}, 'controls', []),
    ('pw5-format-landscape', 'pw5', {'orientation': 'landscape'}, 'controls-format', []),
    ('basic167-text-portrait', 'basic-167', {}, 'controls', []),
    ('basic167-format-landscape', 'basic-167', {'orientation': 'landscape'}, 'controls-format', []),
    ('scribe-text-portrait', 'scribe', {}, 'controls', []),
    ('scribe-format-landscape', 'scribe', {'orientation': 'landscape'}, 'controls-format', []),
    ('pw5-inherited-dark', 'pw5', {'orientation': 'landscape', 'dark_mode': True}, 'controls-inherited', []),
]

changed = subprocess.check_output(['git', 'diff', '--name-only', 'HEAD'], cwd=sim.ROOT, text=True).splitlines()
added = ['crates/verso/src/screens/controls.rs', 'crates/verso/src/screens/controls/tests.rs',
         'scripts/capture-controls.py', *[f'assets/icons/{name}.svg' for name in
         ['align-left', 'align-justify', 'paragraph-indent', 'paragraph-spaced', 'reader-format']]]
source_hashes = {name: hashlib.sha256((sim.ROOT / name).read_bytes()).hexdigest() for name in sorted(set(changed + added))}
manifest = {'source_files_sha256': source_hashes, 'source': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=sim.ROOT, text=True).strip(),
            'tracked_diff_sha256': hashlib.sha256(subprocess.check_output(['git', 'diff', 'HEAD'], cwd=sim.ROOT)).hexdigest(),
            'binary_sha256': hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),
            'note': 'I2.2-R source-based reference hosts. Only two comparison sheets are published; raw captures remain outside the checkout. Not device acceptance or complete Reader Settings.', 'cases': []}
for name, device, preferences, screen, steps in cases:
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
                              'state': str(data), 'sha256': hashlib.sha256(png.read_bytes()).hexdigest()})
    print(png)
(OUT / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
