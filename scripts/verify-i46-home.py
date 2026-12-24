#!/usr/bin/env python3
"""I4.6.B fresh production-binary Home/menu/Details receipts.
Uses real local EPUB metadata/art and isolated native BookState fixtures. Never
modifies source books or live data. Additional permutations are structured receipts,
not review sheets. Run cargo build first. VERSO_I46_BOOKS can select another library.
"""
import hashlib
import json
import os
from pathlib import Path
import shutil
import sim

OUT = sim.out_dir('verso-i46-home', clean=True, root=sim.work_dir())
source = Path(os.environ.get('VERSO_I46_BOOKS', sim.ROOT.parent / 'epub'))
files = sorted(source.glob('*.epub'))
assert len(files) >= 17, 'Need at least seventeen actual EPUBs for the display limits'
library = OUT / 'Library'
library.mkdir()
featured_source = next(p for p in files if p.name.startswith('Exercised'))
chosen = [featured_source] + [p for p in files if p != featured_source][:19]
for p in chosen:
    shutil.copy2(p, library / p.name)
state = sim.state(OUT / 'state', settings={'setup_complete': True})
representatives={'home-portrait-page2','home-landscape-page2','home-hidden','home-metadata','book-menu','book-details','synopsis'}
report = {'batch': 'I4.6.B', 'binary_sha256': hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(), 'cases': []}

def point(x, y, wide=False):
    scale = 1236 / 360
    return round(x * scale), round(y * scale)

def tap_rect(r):
    return sim.tap((r[0] + r[2] // 2, r[1] + r[3] // 2))

def run(name, steps=(), wide=False, data=state):
    png = OUT / (name + '.png')
    sim.run(png, [*steps, '--settle'], data, library,
            size=((1648, 1236), 300) if wide else ((1236, 1648), 300),
            log=OUT / (name + '.log'))
    result = json.loads(png.with_suffix('.state.json').read_text())
    if name not in representatives: png.unlink(missing_ok=True)
    report['cases'].append({'name': name, 'state': result})
    return result

# Complete source scan/cover cache. Initial values are native unread state.
run('scan')
index = json.loads((state / 'library.json').read_text())
feature = next(b for b in index['books'] if Path(b['path']).name == featured_source.name)
# Use the engine's own first saved anchor/page for the featured book.
reader = run('reader-seed', ['--book', feature['path'], '--key', 'next'])
assert reader['screen'] == 'Reader', reader
saved = json.loads((state / 'books' / (feature['id'] + '.json')).read_text())
assert saved['position'], saved
# Other recents model previously opened books with unknown positions/progress.
# Their metadata, availability, identity and artwork remain the scanner's facts.
for i, book in enumerate(index['books']):
    if book['id'] == feature['id']: continue
    (state / 'books' / (book['id'] + '.json')).write_text(json.dumps({'last_opened': 1000 + i}))
saved['last_opened'] = 2000
(state / 'books' / (feature['id'] + '.json')).write_text(json.dumps(saved))
(state / 'home.json').unlink(missing_ok=True)
base = run('home-portrait', ['--settle', '--tap', ','.join(map(str, point(288,22)))])
assert base['home']['capacity'] == 4 and len(base['home']['candidates']) == 12
assert base['home']['featured']['full_metadata']
assert len(base['home']['visible']) == 4 and base['home']['pages'] == 3

def swipe(result, direction='left'):
    x,y,w,h = result['home']['body']
    start = (x + w*3//4, y + min(h//2, 100))
    end = (x + w//4, start[1])
    if direction == 'right': start,end = end,start
    if direction == 'up': end = (start[0], y - 100)
    return ['--swipe', f'{start[0]},{start[1]},{end[0]},{end[1]}']

left = swipe(base)
later = run('home-portrait-page2', left)
last = run('home-portrait-page3', left*2)
boundary = run('home-boundary', left*3)
assert [later['home']['page'],last['home']['page'],boundary['home']['page']] == [2,3,3]
assert len(set(v['id'] for r in (base,later,last) for v in r['home']['visible'])) == 12
assert base['navigation'] == later['navigation'] == last['navigation']
land = run('home-landscape', wide=True)
assert land['home']['capacity'] == 5 and len(land['home']['candidates']) == 15
land_later = run('home-landscape-page2', swipe(land), wide=True)
assert land_later['home']['page'] == 2 and len(land_later['home']['visible']) == 5
# Book taps and long press go through production hit testing.
cover = base['home']['featured']['cover']; at = (cover[0]+cover[2]//2,cover[1]+cover[3]//2)
menu_steps = ['--long-press', f'{at[0]},{at[1]}']
menu = run('book-menu', menu_steps)
assert menu['book_menu']['page'] == 1 and menu['screen'] == 'Home'
actions = {a['label']:a['rect'] for a in menu['book_menu']['actions']}
assert 'Pin to Home' in actions and 'Remove from Home' in actions and 'Select in Library' in actions
menu_land_steps=['--long-press',','.join(map(str,(land['home']['featured']['cover'][0]+land['home']['featured']['cover'][2]//2,land['home']['featured']['cover'][1]+land['home']['featured']['cover'][3]//2)))]
menu_land=run('book-menu-landscape',menu_land_steps,wide=True)
land_actions={a['label']:a['rect'] for a in menu_land['book_menu']['actions']}
details_land=run('book-details-landscape',menu_land_steps+tap_rect(land_actions['Details']),wide=True)
assert details_land['details']['title']==feature['metadata']['title']
details_steps = menu_steps + tap_rect(actions['Details'])
details = run('book-details', details_steps)
assert details['details']['title'] == feature['metadata']['title']
assert details['details']['path'] == feature['path']
assert details['details']['cover'][2:] == [round(100*1236/360),round(150*1236/360)]
if 'Synopsis' in actions:
    synopsis = run('synopsis', menu_steps + tap_rect(actions['Synopsis']))
    assert synopsis['synopsis']['pages'] > 1
    sx,sy,sw,sh=synopsis['synopsis']['body']
    swipe_synopsis=['--swipe',f'{sx+sw*3//4},{sy+sh//2},{sx+sw//4},{sy+sh//2}']
    synopsis2=run('synopsis-page2',menu_steps+tap_rect(actions['Synopsis'])+swipe_synopsis)
    assert synopsis2['synopsis']['page']==2
# Reader opens from native metadata, saves a new presented position, closes through
# the existing Top Drawer save gate, and reopens at that authoritative anchor.
reader_again = run('reader-reopen', ['--book',feature['path']])
assert reader_again['presented']['position'] == saved['position']
drawer_home_x = sim.mm(5,300)+sim.mm(9,300)//2-sim.mm(2,300)
drawer_home_y = sim.mm(.35,300)+sim.mm(11.2,300)//2
close_steps = ['--book',feature['path'],'--key','next','--swipe','618,1,618,400',*sim.tap((drawer_home_x,drawer_home_y)),'--settle']
returned = run('reader-close-home', close_steps)
assert returned['screen']=='Home' and returned['home']['page']==1
assert returned['home']['reader_context']['id']==feature['id']
returned_anchor = json.loads((state/'books'/(feature['id']+'.json')).read_text())['position']
reopened = run('reader-reopened-after-close', ['--book',feature['path']])
assert reopened['presented']['position']==returned_anchor
# Hidden shelf retains native data but reclaims the approved solo composition.
settings = json.loads((state/'settings.json').read_text())
settings['home_recent_books'] = False
(state/'settings.json').write_text(json.dumps(settings))
hidden = run('home-hidden')
hidden_land = run('home-hidden-landscape', wide=True)
progress_menu = run('home-progress-menu', tap_rect(hidden['home']['progress_hit']))
x,y,w,h = progress_menu['progress_menu']
assert x>=0 and y>=0 and x+w<=1236 and y+h<=1648
assert not hidden['home']['visible'] and hidden['home']['pages'] == 0
assert hidden['home']['featured']['cover'][2:] == [515,772]
settings['home_recent_books'] = True
(state/'settings.json').write_text(json.dumps(settings))
# A fresh Start reading shelf has the same bounds, without any fabricated history.
start_state = sim.state(OUT/'start-state', settings={'setup_complete': True})
start = run('start-reading', data=start_state)
assert start['home']['featured'] is None and start['home']['pages'] == 3
start2 = run('start-reading-page2', swipe(start), data=start_state)
assert start2['home']['page'] == 2
# Empty Library must be a completed native scan, not an incomplete snapshot.
empty_lib = OUT/'Empty'; empty_lib.mkdir()
empty_state = sim.state(OUT/'empty-state', empty_lib, {'setup_complete': True})
sim.run(OUT/'empty.png', ['--settle'], empty_state, empty_lib, size=((1236,1648),300))
empty = json.loads((OUT/'empty.state.json').read_text())
assert empty['home']['prompt'] == 'Your library is empty.'
(OUT/'empty.png').unlink(missing_ok=True)
report['cases'].append({'name':'empty','state':empty})
# Source metadata fixture: explicit subtitle, long standalone title, missing author/art.
metadata_file = library/'metadata-fixture.md'
metadata_title = 'A Patient Reader Following a Long and Winding Path Through the Library'
metadata_subtitle = 'An explicit subtitle from the original native verification fixture'
metadata_file.write_text('---\ntitle: '+metadata_title+'\nsubtitle: '+metadata_subtitle+'\n---\n\n# Original fixture\n\n'+'The lights beside the harbour changed as the tide turned. '*100)
metadata_state = sim.state(OUT/'metadata-state', settings={'home_recent_books':False})
run('metadata-reader', ['--book',str(metadata_file)], data=metadata_state)
metadata_home = run('home-metadata', ['--settle','--tap',','.join(map(str,point(288,22)))], data=metadata_state)
assert metadata_home['home']['featured']['title'] == metadata_title
assert metadata_home['home']['featured']['subtitle'] == metadata_subtitle
assert metadata_home['home']['featured']['author'] == ''
(OUT/'verification.json').write_text(json.dumps(report, indent=2))
print(json.dumps({'cases':len(report['cases']), 'binary_sha256':report['binary_sha256'], 'out':str(OUT)}))
