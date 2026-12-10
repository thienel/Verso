#!/usr/bin/env python3
"""Compare real Reader navigation presentations against numeric-jump references.

Only a structured receipt is retained. Private temporary PNGs exercise the actual
headless panel and FrameDiff; all app/state/book paths are isolated via sim.py.
Run --expect-bug against the pre-fix binary with --slow-drag support to reproduce.
"""
import argparse
import hashlib
import json
import shutil
from pathlib import Path
import tempfile

from PIL import Image, ImageChops
import sim

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--binary', type=Path, default=sim.VERSO)
parser.add_argument('--out', type=Path, required=True)
parser.add_argument('--expect-bug', action='store_true')
args = parser.parse_args()
sim.VERSO = args.binary.resolve()
receipt = {'binary_sha256': hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),
           'fixture_sha256': hashlib.sha256((sim.FIXTURES / 'reader.epub').read_bytes()).hexdigest(),
           'scope': 'Production Library/Reader/verso-book, real EPUB, raw touch detector, FrameDiff/headless panel; no device access.',
           'cases': []}

with tempfile.TemporaryDirectory(prefix='verso-menu-sync-') as tmp:
    root = Path(tmp)
    # Freeze the executable for every case even if the shared build cache changes.
    snapshot = root / 'verso'
    shutil.copy2(sim.VERSO, snapshot)
    sim.VERSO = snapshot
    assert hashlib.sha256(snapshot.read_bytes()).hexdigest() == receipt['binary_sha256']
    books = sim.books(root / 'books', 'reader.epub')

    def run(name, steps, wide=False):
        data = sim.state(root / name, books, {'koreader_progress': False,
            'orientation': 'landscape' if wide else 'portrait',
            'typography': {'size_pt': 15.5},
            'page_layout': {'bottom': {'on': True, 'slots': ['chapter_title', 'page_total', 'percent']}}})
        png = root / (name + '.png')
        sim.run(png, steps, data, books, device='pw5', env={
            'XDG_DATA_HOME': str(data / 'xdg'), 'VERSO_CACHE': str(data / 'cache'), 'VERSO_SIM_LIGHT': 'none'})
        record = json.loads(next((data / 'books').glob('*.json')).read_text())
        state = {k: record.get(k) for k in ['page', 'position', 'progress']}
        state['bookmarks'] = sorted(json.loads(p.read_text())['range']['start']
            for p in (data / 'annotations').glob('*.json')
            if json.loads(p.read_text()).get('kind') == 'bookmark')
        return Image.open(png).copy(), state

    for wide in ([False] if args.expect_bug else [False, True]):
        s = sim.Screen(*(1648, 1236, 300) if wide else (1236, 1648, 300))
        scale = s.w / (480 if wide else 360)
        pt = lambda x, y: (round(x * scale), round(y * scale))
        tap = lambda x, y: s.tap(*pt(x, y))
        number = (290, 52) if wide else (28, 378)
        clear = (453, 124) if wide else (330, 401)
        ret = (400, 124) if wide else (250, 401)
        def jump(page, active=False):
            xy = number if wide or not active else (28, 334)
            return [*tap(*xy), '--edit', 'clear', '--text', str(page), '--edit', 'submit', '--settle']
        opening = [*s.open_book(), '--settle', *tap(240 if wide else 180, 180 if wide else 240)]
        base = [*opening, *jump(26), *tap(*clear)]
        # The portrait fixture has 94 pages in this real 15.5 pt layout. Landscape
        # uses the same fractions; the saved presented coordinate supplies its reference.
        def slider(fraction, active=False):
            x0, width = (312, 120) if wide else (48, 264)
            y = 86.5 if wide else (364 if active else 408)
            return pt(x0 + width * fraction, y)
        def slow(a, b, active=False):
            return ['--slow-drag', ','.join(map(str, (*slider(a, active), *slider(b, active)))), '--settle']
        first = [*base, *slow(25 / 93, 63 / 93)]
        image, state = run(f'{wide}-slow', first, wide)
        if not wide:
            assert state['page'] == 63, state
        reference, expected = run(f'{wide}-numeric', [*base, *jump(state['page'] + 1)], wide)
        assert state == expected, (state, expected)
        same = ImageChops.difference(image, reference).getbbox() is None
        assert same != args.expect_bug, ('slow lift comparison', wide, same)
        receipt['cases'].append({'landscape': wide, 'scenario': 'slow lift after 250 ms dispatch',
            'presented': state, 'whole_panel_matches_numeric_reference': same})
        if args.expect_bug:
            continue
        # Multiple consecutive changes cross both chapter directions while retaining p. 26.
        repeated = [*first, *slow(.68, .92, True), *slow(.92, .08, True), *slow(.08, .68, True)]
        image, state = run(f'{wide}-repeated', repeated, wide)
        reference, expected = run(f'{wide}-repeated-reference', [*base, *jump(state['page'] + 1)], wide)
        assert state == expected
        assert ImageChops.difference(image, reference).getbbox() is None
        # Bookmark the landed page, dismiss and reopen: the entire panel must agree.
        bookmark = (453, 30) if wide else (334, 309)
        bookmarked = [*repeated, *tap(*bookmark), '--settle']
        image, state = run(f'{wide}-bookmark', bookmarked, wide)
        assert state['bookmarks'] == [state['position']], 'bookmark must belong to the landed page'
        revisited, revisited_state = run(f'{wide}-bookmark-revisit',
            [*bookmarked, *slow(.68, .08, True), *slow(.08, .68, True)], wide)
        assert state == revisited_state
        assert ImageChops.difference(image, revisited).getbbox() is None
        reopen = [*bookmarked, *tap(10, 180), *tap(240 if wide else 180, 180 if wide else 240)]
        reopened, reopened_state = run(f'{wide}-reopened', reopen, wide)
        assert state == reopened_state
        assert ImageChops.difference(image, reopened).getbbox() is None
        returned, state = run(f'{wide}-return', [*repeated, *tap(*ret), '--settle'], wide)
        numeric, expected = run(f'{wide}-return-reference', base, wide)
        assert state == expected and state['page'] == 25
        assert ImageChops.difference(returned, numeric).getbbox() is None
        receipt['cases'].append({'landscape': wide,
            'scenario': 'consecutive cross-chapter scrubs, bookmark, dismissal/reopen, Return',
            'whole_panel_matches_numeric_reference': True, 'bookmark_reopen_matches': True,
            'return_presented': state})

args.out.parent.mkdir(parents=True, exist_ok=True)
args.out.write_text(json.dumps(receipt, indent=2) + '\n')
print(args.out)
