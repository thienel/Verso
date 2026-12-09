#!/usr/bin/env python3
"""I2.1 native specimens, not canonical product frames. Build with cargo build.
Uses shared isolated-state helpers; no device, service or real library access.
"""
from pathlib import Path
import sim

# The fork guard rejects any ancestor named Verso, including this checkout.
OUT = sim.out_dir('i21-typography', root=Path.home() / '.cache/verso-redesign/captures')
BOOKS = OUT / 'books'
BOOKS.mkdir(exist_ok=True)
for name, device, preferences in [
    ('pw5-portrait', 'pw5', {}),
    ('pw5-landscape', 'pw5', {'orientation': 'landscape'}),
    ('basic167-portrait', 'basic-167', {}),
    ('scribe-portrait', 'scribe', {}),
    ('pw5-dark', 'pw5', {'dark_mode': True}),
    ('pw5-custom-font', 'pw5', {'ui_font': {
        'name': 'Literata', 'file': str(sim.ROOT / 'assets/fonts/Literata-Regular.ttf'),
    }}),
]:
    data = sim.state(OUT / 'state' / name, BOOKS, preferences)
    runtime = data / 'runtime'
    runtime.mkdir()
    sim.run(OUT / f'{name}.png', data=data, library=BOOKS, device=device, screen='typography',
            env={'XDG_DATA_HOME': str(data / 'xdg'), 'TMPDIR': str(runtime),
                 'VERSO_CACHE': str(data / 'cache')}, quiet=False)
    print(OUT / f'{name}.png')
