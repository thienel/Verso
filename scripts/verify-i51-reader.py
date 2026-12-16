#!/usr/bin/env python3
"""Reader integration journeys on the release binary and disposable libraries."""
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import sim

sim.VERSO = sim.ROOT / 'target/release/verso'
OUT = sim.ROOT.parent / 'Verso Reader Redesign/specs/reader-integration-a/runtime'
OUT.mkdir(parents=True, exist_ok=True)
WORK = Path(tempfile.mkdtemp(prefix='verso-i51-', dir='/private/tmp'))
BOOKS = WORK / 'Library'
BOOKS.mkdir()
sim.epub(BOOKS / 'journey.epub', 'Reader journey', body='<p>One short original passage for terminal Reader integration.</p>')
PDF = WORK / 'PDF'
PDF.mkdir()
shutil.copy2(sim.FIXTURES / 'text.pdf', PDF / 'text.pdf')
sha = lambda p: hashlib.sha256(Path(p).read_bytes()).hexdigest()
report = {'source': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=sim.ROOT, text=True).strip(),
          'binary_sha256': sha(sim.VERSO), 'script_sha256': sha(__file__), 'work': str(WORK), 'cases': [],
          'fixtures': {str(p): sha(p) for p in [BOOKS / 'journey.epub', PDF / 'text.pdf']},
          'limits': ['Desktop PW5 preset; no physical PPW5 acceptance. Unpresented races use native regressions, not CLI timing.']}

def run(name, data, steps, library=BOOKS, capture=False):
    png = OUT / (name + '.png') if capture else WORK / (name + '.png')
    sim.run(png, steps, data, library, device='pw5', log=WORK / (name + '.log'),
            env={'XDG_DATA_HOME': str(data / 'xdg'), 'VERSO_CACHE': str(data / 'cache'),
                 'TMPDIR': '/private/tmp', 'VERSO_SIM_LIGHT': 'none'})
    state = json.loads(png.with_suffix('.state.json').read_text())
    assert state['screen'] == 'Reader' and state['error'] is None and state['ready'], state
    records = list((data / 'books').glob('*.json'))
    assert len(records) == 1
    saved = json.loads(records[0].read_text())
    assert saved['position'] == state['presented']['position']
    assert saved['page'] == state['presented']['page']
    report['cases'].append({'name': name, 'device': 'pw5', 'viewport': state['viewport'], 'steps': steps,
                            'fixture_root': str(library), 'state': state, 'saved': saved,
                            'capture': str(png) if capture else None, 'capture_sha256': sha(png) if capture else None})
    (OUT / 'runtime.json').write_text(json.dumps(report, indent=2) + '\n')
    print(name, 'passed', flush=True)
    return state

for wide in [False, True]:
    orientation = 'landscape' if wide else 'portrait'
    data = sim.state(WORK / orientation, BOOKS, {'orientation': orientation, 'koreader_progress': False})
    opening = ['--book', str(BOOKS / 'journey.epub'), '--settle']
    # Direct open and process restart use the same incumbent Books/Reader path.
    screen = sim.Screen(1648 if wide else 1236, 1236 if wide else 1648, 300)
    base = run('library-open-' + orientation, data, ['--settle', *screen.open_book(), '--settle'])
    assert base['pages'] == 1 and not base['finished']
    end = run('finished-' + orientation, data, [*opening, '--key', 'next', '--settle'], capture=True)
    assert end['overlay'] == 'finished' and end['finished']
    wake = run('wake-' + orientation, data, [*opening, '--key', 'next', '--settle', '--sleep', '--wake', '--settle'])
    assert wake['overlay'] == 'none' and wake['finished'] and wake['presented']['position'] == end['presented']['position']
    other = 'portrait' if wide else 'landscape'
    rotated = run('rotation-' + orientation, data, [*opening, '--turn', other, '--settle', '--turn', orientation, '--settle'])
    assert rotated['presented']['position'] == base['presented']['position']
    pdfdata = sim.state(WORK / ('pdf-' + orientation), PDF, {'orientation': orientation, 'koreader_progress': False})
    pdf = run('pdf-' + orientation, pdfdata, ['--book', str(PDF / 'text.pdf'), '--settle', '--key', 'next', '--settle'], PDF)
    again = run('pdf-reopen-' + orientation, pdfdata, ['--book', str(PDF / 'text.pdf'), '--settle'], PDF)
    assert pdf['presented']['position'] == again['presented']['position']
assert sha(PDF / 'text.pdf') == sha(sim.FIXTURES / 'text.pdf')
print(OUT)
