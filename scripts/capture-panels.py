#!/usr/bin/env python3
"""Four I2.3 review captures, isolated through existing sim helpers.
Build cargo build --locked -p verso first. No device or real book/state access.
"""
from pathlib import Path
import hashlib
import json
import subprocess
import sim
import sys

NOTES_ONLY = '--notes-only' in sys.argv
OUT = sim.out_dir('i23r-notes' if NOTES_ONLY else 'i23-panels', root=Path.home() / '.cache/verso-redesign/captures', clean=True)
BOOKS = OUT / 'books'
BOOKS.mkdir(exist_ok=True)
cases = [
    ('pw5-note-portrait', 'pw5', {}, 'panels-note', []),
    ('basic167-note-landscape', 'basic-167', {'orientation': 'landscape'}, 'panels-note', []),
    ('pw5-folder-portrait', 'pw5', {}, 'panels-folder', []),
    ('pw5-recovery-landscape', 'pw5', {'orientation': 'landscape'}, 'panels-recovery', []),
]
if NOTES_ONLY:
    cases = cases[:2]
changed = subprocess.check_output(['git', 'diff', '--name-only', 'HEAD'], cwd=sim.ROOT, text=True).splitlines()
added = ['crates/verso/src/screens/panels.rs', 'crates/verso/src/screens/panels/tests.rs',
         'crates/verso/src/ui/widgets/feedback.rs', 'scripts/capture-panels.py',
         *[f'assets/icons/{n}.svg' for n in ['keyboard-backspace', 'keyboard-enter', 'keyboard-shift', 'keyboard-left', 'keyboard-right', 'panel-alert']]]
manifest = {
    'source': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=sim.ROOT, text=True).strip(),
    'source_files_sha256': {n: hashlib.sha256((sim.ROOT / n).read_bytes()).hexdigest() for n in sorted(set(changed + added))},
    'design_checkpoint': 'c29c060',
    'frozen_sources_sha256': {n: hashlib.sha256((sim.ROOT.parent / 'Verso Reader Redesign' / n).read_bytes()).hexdigest() for n in [
        'src/components/Primitives.tsx', 'src/components/TextKeyboard.tsx', 'src/components/PaginationMockups.tsx',
        'src/components/NoteEditorScreens.tsx', 'src/components/LifecycleScreens.tsx', 'src/components/Icons.tsx',
        'src/components/home-library/Panels.tsx', 'src/components/home-library/FilePanels.tsx',
        'src/components/home-library/home-library.css']},
    'binary_sha256': hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),
    'note': 'I2.3 desktop fixtures from frozen source. No feature persistence or service simulation. Adopted multiline Return inserts a newline; panel Save owns confirmation. Legacy callers remain unchanged. Not owner or physical acceptance.',
    'cases': [],
}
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
