#!/usr/bin/env python3
"""I4.8.C production owners, isolated state, lean captures and structured receipts."""
from pathlib import Path
import hashlib, json, shutil, subprocess
import sim
OUT = sim.out_dir('verso-i48c', clean=True, root=sim.work_dir())
LIB = sim.books(OUT / 'Library', 'selection.epub')
DEFAULT = ['dark_mode', 'orientation', 'connections', 'refresh']
NINE = [*DEFAULT, 'wifi', 'bluetooth', 'ssh', 'transfer', 'sleep']
BASE = sim.state(OUT / 'base', LIB, {'drawer_tiles': DEFAULT, 'drawer_enabled': True})
REPORT = {'batch': 'I4.8.C', 'source': subprocess.check_output(['git', '-C', str(sim.ROOT), 'rev-parse', 'HEAD'], text=True).strip(),
          'binary_sha256': hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(), 'cases': []}
KEEP = {'portrait', 'landscape', 'disabled', 'maximum', 'connections', 'orientation', 'selected', 'selected-paged', 'available', 'save-failure', 'capability-1', 'maximum-dark'}
def clone(name, settings=None):
    p = OUT / ('state-' + name); shutil.copytree(BASE, p)
    if settings:
        raw = json.loads((p / 'settings.json').read_text()); raw.update(settings); (p / 'settings.json').write_text(json.dumps(raw))
    return p

def raw(st): return json.loads((st / 'settings.json').read_text())
def tap(rect):
    if isinstance(rect, dict): rect = [rect[k] for k in ['x', 'y', 'w', 'h']]
    x, y, w, h = rect; return ['--tap', f'{x+w//2},{y+h//2}']
def opening(wide=False): return ['--swipe', '720,10,720,700' if wide else '540,10,540,800']
def tile(r, id): return next(x['rect'] for x in r['drawer']['tiles'] if x['id'] == id)
def run(name, steps=(), state=BASE, wide=False, screen=None, env=None, device=None, checkpoints=None):
    p = OUT / (name + '.png')
    sim.run(p, [*steps, '--settle'], state, LIB, size=((1080,1440),300), screen=screen, env=env, device=device,
            checkpoints=checkpoints, log=OUT/(name+'.log'))
    r = json.loads(p.with_suffix('.state.json').read_text())
    REPORT['cases'].append({'name': name, 'state': r})
    if name=='maximum-dark':
        from PIL import Image
        image=Image.open(p).convert('L');d=r['drawer']
        x,y,w,h=next(t['rect']for t in d['tiles']if t['id']=='wifi')
        assert image.getpixel((x+24,y+24))==0x22, 'approved dark unavailable row at native 16-level gray'
    if name not in KEEP: p.unlink(missing_ok=True)
    (OUT/'verification.json').write_text(json.dumps(REPORT, indent=2)); return r

for wide in [False, True]:
    suffix = '-wide' if wide else ''
    st = clone('drawer'+suffix, {'orientation': 'landscape' if wide else 'portrait'})
    r = run('landscape' if wide else 'portrait', opening(wide), st, wide, env={'VERSO_SIM_LIGHT':'warm'})
    d = r['drawer']; assert len(d['tiles']) == 4 and d['child'] == 'none'
    assert d['rect'] == ([576,0,864,1080] if wide else [0,0,1080,621]), d
    assert d['clock']['rect'][0] + d['clock']['rect'][2]//2 == d['rect'][0]+d['rect'][2]//2
    assert all(t['rect'][3] == 168 for t in d['tiles'])
    assert d['home'][2:] == [132,132] and d['settings'][2:] == [132,132]
    # Two outside interactions: child -> one parent -> underlying caller, consumed.
    steps = opening(wide) + tap(tile(r, 'connections'))
    child = run('connections' if not wide else 'connections-wide', steps, st, wide)
    assert child['drawer']['child'] == 'connections'
    wifi = next(x for x in child['drawer']['connections'] if x['service']=='Wi-Fi')
    assert not wifi['enabled'] and 'unavailable' in wifi['detail']
    assert all(x['target'][2:] == [132,132] for x in child['drawer']['connections'])
    outside = ['--tap', '20,950' if wide else '20,1300']
    parent = run('child-outside'+suffix, steps+outside, st, wide); assert parent['drawer']['child']=='none'
    closed = run('caller-restored'+suffix, steps+outside+outside, st, wide); assert closed['drawer'] is None
    escaped = run('child-escape'+suffix, steps+['--edit','dismiss'], st, wide); assert escaped['drawer']['child']=='none'
    # Contextual Orientation, manual choice closes; stored policy locks through B adapter.
    steps = opening(wide)+tap(tile(r,'orientation'))
    orient = run('orientation' if not wide else 'orientation-wide', steps, st, wide)
    assert orient['drawer']['child']=='orientation'
    run('manual-lock'+suffix, steps+tap(orient['drawer']['orientation_arrows'][0]), st, wide)
    assert raw(st).get('auto_rotate','off')=='off'
    # Settings root Close restores the invoking drawer and caller.
    settings = run('settings-invoked'+suffix, opening(wide)+tap(d['settings']), st, wide)
    assert settings['settings_drawer_origin'] and settings['drawer'] is None
    close = ['--tap', '1356,66' if wide else '996,66']
    back = run('settings-restored'+suffix, opening(wide)+tap(d['settings'])+close, st, wide)
    assert back['drawer'] is not None and not back['settings_drawer_origin']

for name, prefs in [('disabled', {'drawer_enabled':False}), ('maximum', {'drawer_tiles':NINE})]:
    st=clone(name, {'orientation':'landscape', **prefs}); r=run(name,opening(True),st,True,env={'VERSO_SIM_LIGHT':'warm'})
    assert len(r['drawer']['tiles'])==(0 if name=='disabled' else 9)
    assert raw(st)['drawer_tiles']==prefs.get('drawer_tiles', DEFAULT)
    if name=='maximum': assert max(x['rect'][1]+x['rect'][3] for x in r['drawer']['tiles'])<=r['drawer']['handle'][1]
for lights, count in [('none',0),('white',1),('warm',2)]:
    r=run('lighting-'+lights,opening(),clone(lights),env={'VERSO_SIM_LIGHT':lights,'VERSO_SIM_BATTERY':'none'})
    assert len(r['drawer']['sliders'])==count
for visible, choices in [(0,['page_animation','swap_page_buttons','sync']), (1,['refresh','swap_page_buttons','sync']), (2,['dark_mode','orientation','swap_page_buttons'])]:
    st=clone('cap'+str(visible),{'drawer_tiles':choices,'orientation':'landscape' if visible==1 else 'portrait'})
    r=run('capability-'+str(visible),opening(visible==1),st,wide=visible==1,device='basic-167');assert len(r['drawer']['tiles'])==visible
    assert raw(st)['drawer_tiles']==choices and raw(st)['drawer_enabled'] is True
run('dark',opening(),clone('dark',{'dark_mode':True}))
run('maximum-dark',opening(True),clone('maximum-dark',{'orientation':'landscape','dark_mode':True,'drawer_tiles':NINE}),True)

# Native editor controls and durable outcomes, including restart and unavailable slots.
st=clone('editor');r=run('selected',state=st,screen='settings/top-drawer')
assert r['tab']=='selected' and r['configured']==DEFAULT and not r['saving']
assert all(x['rect']['h']==132 and x['action']['w']==132 for x in r['rows'])
# Reorder swaps saved neighbors and immediately survives restart.
r=run('reorder',tap(r['rows'][0]['down']),st,screen='settings/top-drawer');assert raw(st)['drawer_tiles']==['orientation','dark_mode','connections','refresh']
r=run('editor-restart',state=st,screen='settings/top-drawer');assert r['configured']==raw(st)['drawer_tiles']
r=run('available',tap(r['tabs'][1]),st,screen='settings/top-drawer');assert r['tab']=='available'
chosen=r['candidates'][r['rows'][0]['index']]
r=run('add',tap(r['tabs'][1])+tap(r['rows'][0]['action']),st,screen='settings/top-drawer')
assert r['tab']=='available' and raw(st)['drawer_tiles'][-1]==chosen
r=run('visibility',tap(r['visibility']),st,screen='settings/top-drawer');assert not raw(st)['drawer_enabled']
kept=raw(st)['drawer_tiles'];r=run('visibility-restored',tap(r['visibility']),st,screen='settings/top-drawer');assert raw(st)['drawer_enabled'] and raw(st)['drawer_tiles']==kept
st=clone('paged',{'orientation':'landscape','drawer_tiles':NINE});r=run('selected-paged',['--key','next'],st,True,'settings/top-drawer')
assert r['pagination']['pages']>1 and r['capacity']==4 and r['pagination']['page']==2

# Ordinary real atomic pre-rename failure; confirmed state and context survive.
st=clone('failure');r=run('failure-owner',state=st,screen='settings/top-drawer');owner=r;before=(st/'settings.json').read_bytes();marker=OUT/'block-save'
def obstruct(_): (st/'settings.json.tmp').mkdir()
r=run('save-failure',['--checkpoint',str(marker)]+tap(r['rows'][0]['down']),st,screen='settings/top-drawer',checkpoints={marker:obstruct})
assert r['error'] and not r['saving'] and r['configured']==DEFAULT and r['tab']=='selected'
assert (st/'settings.json').read_bytes()==before
(st/'settings.json.tmp').rmdir()
repair=OUT/'repair-save'
def repair_write(_): (st/'settings.json.tmp').rmdir()
r=run('save-retry',['--checkpoint',str(marker)]+tap(owner['rows'][0]['down'])+['--settle','--checkpoint',str(repair)]+tap(r['retry']),st,screen='settings/top-drawer',checkpoints={marker:obstruct,repair:repair_write})
assert not r['error'] and raw(st)['drawer_tiles'][0]=='orientation'

# Legacy data remains raw and nonblocking. No invalid reconciliation write.
for name, entries in [('short',['wifi']),('r03-ten',NINE+['sync']),('r03-eleven',NINE+['sync','report']),('unknown',['wifi','future_widget',{'bad':7}])]:
    st=clone(name,{'drawer_tiles':entries,'future':{'kept':[1,False]},'version':73});before=(st/'settings.json').read_bytes()
    r=run('legacy-'+name,state=st,screen='settings/top-drawer');assert r['compatibility']
    assert (st/'settings.drawer-v1.original.json').read_bytes()==before
    assert (st/'settings.json').read_bytes()==before
    assert raw(st)['drawer_tiles']==entries and raw(st)['version']==73
# Accepted Reader zones and position owner: opening/dismissing is consumed.
st=clone('reader');prefix=['--book',str(LIB/'selection.epub'),'--settle']
baseline=run('reader-baseline',prefix,st)
assert baseline['screen']=='Reader' and baseline['presented'] and baseline['ready']
opened=run('reader-top-zone',prefix+['--tap','540,100'],st)
assert opened['drawer'] and opened['presented']['position']==baseline['presented']['position']
closed=run('reader-restored',prefix+opening()+['--tap','20,1300'],st)
assert closed['drawer'] is None and closed['overlay']=='none' and closed['presented']['position']==baseline['presented']['position']
# Library caller restores its navigation; fixed Home uses the existing route.
st=clone('library');home=run('home-owner',state=st);library_steps=tap(home['navigation']['library'])
library=run('library-owner',library_steps,st);assert library.get('library') is not None
r=run('library-restored',library_steps+opening()+['--tap','20,1300'],st)
assert r['library']['page']==library['library']['page'] and r['drawer'] is None
r=run('library-drawer',library_steps+opening(),st)
r=run('library-home',library_steps+opening()+tap(r['drawer']['home']),st);assert r.get('library') is None
# Actual display preferences through the drawer's native action adapters.
for name,id,device,key in [('animation','page_animation','pw6','page_animation'),('buttons','swap_page_buttons','oasis3','swap_page_buttons'),('dark-toggle','dark_mode','pw6','dark_mode')]:
    st=clone(name,{'drawer_tiles':[id,'orientation','refresh']})
    r=run(name+'-owner',opening(),st,device=device)
    r=run(name+'-action',opening()+tap(tile(r,id)),st,device=device)
    assert raw(st)[key] is True
    if id!='dark_mode':assert next(t for t in r['drawer']['tiles']if t['id']==id)['state']=='On'
REPORT['passed']=len(REPORT['cases']);(OUT/'verification.json').write_text(json.dumps(REPORT,indent=2))
print(f"PASS: {REPORT['passed']} native scenarios; SHA256 {REPORT['binary_sha256']}")
