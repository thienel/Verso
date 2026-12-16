#!/usr/bin/env python3
"""Application journeys through the release binary with disposable libraries.

Controlled worker/Details/removal races live in native owner tests; this runner
records actual App navigation, persisted identity, capability and recovery paths.
"""
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import sim

sim.VERSO = sim.ROOT / 'target/release/verso'
OUT = sim.ROOT.parent / 'Verso Reader Redesign/specs/application-integration-b/runtime'
OUT.mkdir(parents=True, exist_ok=True)
WORK = Path(tempfile.mkdtemp(prefix='verso-i51b-', dir='/private/tmp'))
LIB = WORK / 'Library'
LIB.mkdir()
sim.epub(LIB / 'first.epub', 'First journey', author='A. Reader', series='Journey', index='1', subjects=['Travel'])
sim.epub(LIB / 'second.epub', 'Second journey', author='A. Reader', series='Journey', index='2', subjects=['Travel'])
sim.epub(LIB / 'Hybrid/Nested/third.epub', 'Third journey', author='B. Reader', subjects=['Essays'])
shutil.copy2(sim.FIXTURES / 'text.pdf', LIB / 'atlas.pdf')
for n in range(9):
    (LIB / f'Empty {n}').mkdir()
sha = lambda p: hashlib.sha256(Path(p).read_bytes()).hexdigest()
report = {'source': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=sim.ROOT, text=True).strip(),
          'binary_sha256': sha(sim.VERSO), 'script_sha256': sha(__file__), 'work': str(WORK),
          'fixtures': {str(p.relative_to(LIB)): sha(p) for p in LIB.rglob('*') if p.is_file()}, 'cases': [],
          'limits': ['Desktop PW5 preset only; no physical acceptance.',
                     'Controlled races/captures use native owner regressions, not CLI timing.',
                     'Statistics timing eligibility uses monotonic owner tests; short CLI sessions do not assert measured reading time.']}

def run(name, data, steps=(), library=LIB, screen=None, checkpoints=None):
    png = WORK / (name + '.png')
    sim.run(png, ['--settle', *steps, '--settle'], data, library, device='pw5', screen=screen,
            checkpoints=checkpoints, log=WORK / (name + '.log'),
            env={'XDG_DATA_HOME': str(data / 'xdg'), 'VERSO_CACHE': str(data / 'cache'),
                 'TMPDIR': '/private/tmp', 'VERSO_SIM_LIGHT': 'none'})
    state = json.loads(png.with_suffix('.state.json').read_text())
    report['cases'].append({'name': name, 'steps': steps, 'state': state, 'data': str(data),
                            'library': str(library), 'screen_entry': screen, 'log_sha256': sha(WORK / (name + '.log'))})
    (OUT / 'runtime.json').write_text(json.dumps(report, indent=2) + '\n')
    print(name, 'executed', flush=True)
    return state

def tap(rect):
    if isinstance(rect, dict):
        rect = [rect[k] for k in ['x', 'y', 'w', 'h']]
    x, y, w, h = rect
    return ['--tap', f'{x+w//2},{y+h//2}']

def point(x, y):
    return ['--tap', f'{round(x*1236/360)},{round(y*1236/360)}']

def action(menu, label):
    return tap(next(x['rect'] for x in menu['actions'] if x['label'] == label))

def long(rect):
    return ['--long-press', f'{rect[0]+rect[2]//2},{rect[1]+rect[3]//2}']

for wide in [False, True]:
    orientation = 'landscape' if wide else 'portrait'
    data = sim.state(WORK / orientation, LIB, {'orientation': orientation, 'koreader_progress': False,
                                             'show_empty_folders': True})
    close = point(458 if wide else 338, 22)
    home = run('home-' + orientation, data)
    assert home['screen'] == 'Home'
    enter = tap(home['navigation']['library'])
    library = run('library-' + orientation, data, enter)
    assert library['screen'] == 'Library' and library['library']['empty']['count'] == 9
    assert library['library']['capacity'] > 0
    browse_data = WORK / ('browse-' + orientation)
    shutil.copytree(data, browse_data)
    browse_steps = enter + point(80, 69)
    browse = run('browse-picker-' + orientation, browse_data, browse_steps)
    assert len(browse['browse_picker']['rows']) == 6
    allbooks = run('all-books-' + orientation, browse_data, browse_steps + tap(browse['browse_picker']['rows'][1]))
    assert allbooks['library']['browse'] == 'All books'
    book = next(x for x in library['library']['visible'] if x['id'])
    menu_steps = enter + long(book['cell'])
    menu = run('book-menu-' + orientation, data, menu_steps)
    assert menu['book_menu']['id'] == book['id']
    detail_steps = menu_steps + action(menu['book_menu'], 'Details')
    details = run('details-' + orientation, data, detail_steps)
    assert details['details']['id'] == book['id'], details
    returned = run('details-return-' + orientation, data, detail_steps + close)
    assert returned['screen'] == 'Library' and returned['library']['page'] == 1
    # The exact Library caller survives Settings, repeated rotation and Close.
    swipe = ['--swipe', '600,10,600,700']
    drawer = run('library-drawer-' + orientation, data, enter + swipe)
    settings_steps = enter + swipe + tap(drawer['drawer']['settings'])
    settings = run('settings-' + orientation, data, settings_steps)
    assert settings['screen'] == 'settings-root' and len(settings['rows']) == 6
    search_steps = settings_steps + tap(settings['search']) + ['--text', 'page', '--edit', 'submit']
    search = run('settings-search-' + orientation, data, search_steps)
    assert search['screen'] == 'settings-search' and search['query'] == 'page' and not search['keyboard']
    selected = next(x for x in search['results'] if x['row'] == 'page_numbers')
    search_return = run('settings-search-return-' + orientation, data, search_steps + tap(selected['rect']) + close)
    assert search_return['screen'] == 'settings-search' and search_return['query'] == 'page'
    other = 'portrait' if wide else 'landscape'
    restored = run('settings-rotation-return-' + orientation, data,
                   settings_steps + ['--turn', other, '--settle', '--turn', orientation, '--settle'] + close)
    assert restored['drawer'] and restored['settings_drawer_origin'] is False
    # A real short EPUB reaches Finished and its checked direct-open card.
    opening = ['--book', str(LIB / 'first.epub'), '--settle']
    reader = run('reader-' + orientation, data, opening)
    assert reader['screen'] == 'Reader' and reader['ready'] and reader['error'] is None
    reader_id = reader['book']
    # The query is asynchronous and checked again on a later native tick.
    ending = opening + ['--key', 'next', '--settle', '--settle', '--settle']
    end = run('finished-' + orientation, data, ending)
    assert end['overlay'] == 'finished' and end['finished']
    assert end['finished_v2']['recommendations'], 'Known eligible series member must be offered'
    card = end['finished_v2']['recommendations'][0]
    nextbook = run('finished-direct-open-' + orientation, data, ending + tap(card['rect']))
    assert nextbook['screen'] == 'Reader' and nextbook['book'] == card['id'] and nextbook['ready']
    finished_home = run('finished-home-' + orientation, data, ending + tap(end['finished_v2']['home']))
    assert finished_home['screen'] == 'Home'
    assert end['finished_v2']['shortcuts'], 'The eligible series fixture owns a contextual destination'
    shortcut = end['finished_v2']['shortcuts'][0]
    contextual = run('finished-contextual-library-' + orientation, data, ending + tap(shortcut['rect']))
    assert contextual['screen'] == 'Library' and contextual['library']['temporary_reveal']
    # App coverage/Settings restoration preserves the same presented anchor.
    rd = run('reader-drawer-' + orientation, data, opening + swipe)
    reader_settings = opening + swipe + tap(rd['drawer']['settings'])
    returned = run('reader-settings-return-' + orientation, data, reader_settings + close + point(20, 340 if wide else 465))
    assert returned['screen'] == 'Reader' and returned['book'] == reader_id
    assert returned['presented']['position'] == reader['presented']['position']
    second = run('switch-book-' + orientation, data, ['--book', str(LIB / 'second.epub'), '--settle'])
    assert second['book'] != reader_id and second['ready']
    reopened = run('reopen-first-' + orientation, data, opening)
    assert reopened['book'] == reader_id and reopened['presented']['position'] == reader['presented']['position']
    pdf = run('pdf-' + orientation, data, ['--book', str(LIB / 'atlas.pdf'), '--settle', '--key', 'next', '--settle'])
    again = run('pdf-reopen-' + orientation, data, ['--book', str(LIB / 'atlas.pdf'), '--settle'])
    assert pdf['pdf'] is not None and pdf['presented']['position'] == again['presented']['position']
    # Overview / Calendar / Books / close all use the actual Home entry.
    fresh = run('home-after-reader-' + orientation, data)
    stats_steps = tap(fresh['navigation']['stats'])
    stats = run('statistics-' + orientation, data, stats_steps)
    assert stats['screen'] == 'Statistics'
    cal = run('calendar-' + orientation, data, stats_steps + point(447 if wide else 186, 180 if wide else 457))
    assert cal['tab'] == 'Calendar'
    statbooks = run('statistics-books-' + orientation, data, stats_steps + point(447 if wide else 262, 224 if wide else 457))
    assert statbooks['tab'] == 'Books'
    statsreturn = run('statistics-close-' + orientation, data, stats_steps + close)
    assert statsreturn['screen'] == 'Home'
    # Unreadable stats is not silently rendered as a measured zero.
    damaged = sim.state(WORK / ('stats-failure-' + orientation), LIB, {'orientation': orientation})
    (damaged / 'stats').write_text('Unreadable journal directory fixture')
    unavailable = run('statistics-unavailable-' + orientation, damaged, stats_steps)
    assert unavailable['health'] == 'Unavailable' and unavailable['status']

# A real malformed fixed-format source reaches the existing open failure owner.
# crengine intentionally accepts plain text in an EPUB-named file, so use the
# strict PDF adapter to make the failure fixture unambiguous.
badlib = WORK / 'Damaged'
badlib.mkdir()
(badlib / 'broken.pdf').write_bytes(b'Invalid fixed-format PDF fixture')
data = sim.state(WORK / 'damaged-state', badlib, {'koreader_progress': False})
failed = run('damaged-open', data, ['--book', str(badlib / 'broken.pdf'), '--settle'], badlib)
assert failed['screen'] == 'Reader' and failed['error'] and not failed['ready']
back = run('damaged-open-back', data, ['--book', str(badlib / 'broken.pdf'), '--settle'] + point(292, 450), badlib)
assert back['screen'] == 'Home'
assert all(not json.loads(p.read_text()).get('position') for p in (data / 'books').glob('*.json'))
# The fixed-format/EPUB files are copied/generated fixture data only.
assert sha(LIB / 'atlas.pdf') == sha(sim.FIXTURES / 'text.pdf')
assert report['binary_sha256'] == sha(sim.VERSO), 'Binary changed during the journey batch'
print('PASS', len(report['cases']), 'native release journeys', OUT, flush=True)
