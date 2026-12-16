#!/usr/bin/env python3
"""D disposable native lifecycle evidence; no real services or device access."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import sys
import sim

sim.VERSO = sim.ROOT / "target/release/verso"

OUT = sim.ROOT.parent / 'Verso Reader Redesign/specs/system-lifecycle-d/runtime'
OUT.mkdir(parents=True, exist_ok=True)
WORK = Path(tempfile.mkdtemp(prefix='verso-d-', dir='/private/tmp'))
receipt = {'scope': 'Disposable host roots and desktop native UI. Not Linux responder or PPW5 acceptance.', 'cases': []}

def framebuffer():
    source = (sim.ROOT / 'dist/kindle/verso/verso.sh').read_text()
    function = source[source.index('fb_visible_bytes() {'):].split('\n}\n', 1)[0] + '\n}\n'
    for name, stride, virtual, mode, modes, want in [
        ('active', 1000, '1000,4000', 'U:1000x3p-0', 'U:1000x2p-0', 3000),
        ('padded-pw2', 768, '768,4096', '', 'U:758x1024p-0\nU:1024x758p-0', 786432),
        ('padded-landscape', 1032, '1032,4096', '', 'U:758x1024p-0\nU:1024x758p-0', 782256),
        ('unknown', 1000, '1000,4000', '', '', 4000000),
    ]:
        root = WORK / name
        root.mkdir()
        for file, value in [('stride', str(stride)), ('virtual_size', virtual), ('mode', mode), ('modes', modes), ('pan', '0,0')]:
            (root / file).write_text(value + '\n')
        actual = int(subprocess.check_output(['sh', '-c', function + 'fb_visible_bytes'], env={**os.environ, 'FB_SYSFS': str(root)}, text=True))
        assert actual == want, (name, actual, want)
        receipt['cases'].append({'name': name, 'visible_bytes': actual})
    receipt['framebuffer_source_sha256'] = hashlib.sha256(function.encode()).hexdigest()

framebuffer()
if '--framebuffer-only' in sys.argv:
    (OUT / 'framebuffer.json').write_text(json.dumps(receipt, indent=2) + '\n')
    print('4 framebuffer cases passed')
    sys.exit()
LIB = sim.books(WORK / 'Library', 'selection.epub')
receipt['binary_sha256'] = hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()

def tap(rect):
    x, y, w, h = rect
    return ['--tap', f'{x+w//2},{y+h//2}']

def run(name, data, steps=(), screen=None, keep=False, env=None):
    png = OUT / (name + '.png')
    sim.run(png, [*steps, '--settle'], data, LIB, size=((1080, 1440), 300), screen=screen, env=env, log=OUT / (name + '.log'))
    result = json.loads(png.with_suffix('.state.json').read_text())
    receipt['cases'].append({'name': name, 'state': result})
    if not keep:
        png.unlink()
    png.with_suffix('.state.json').unlink()
    return result

for wide in (False, True):
    tag = 'landscape' if wide else 'portrait'
    data = sim.state(WORK / tag, LIB, {'orientation': tag, 'progress_sync': {'on': False}})
    # Same Paths::for_device-derived fork report location as the report owner.
    reports = data / 'device/verso-redesign/reports'
    reports.mkdir(parents=True)
    report = reports / 'crash-20261216-120000.txt'
    report.write_text('Verso crash report - format 3\nSynthetic retained crash evidence\n')
    initial = run('home-' + tag, data, keep=not wide)
    assert initial['crash_notice'] == report.name
    opening = tap(initial['navigation']['clock'])
    opened = run('crash-' + tag, data, opening, keep=True)
    assert 'diagnostic copy' in opened['crash_recovery']['content']
    assert opened.get('drawer') is None
    later = run('later-' + tag, data, opening + tap(opened['crash_recovery']['later']))
    assert later['crash_notice'] == report.name and 'crash_recovery' not in later
    # Sleep/wake preserves the pending crash condition and its recovery owner.
    woke = run('crash-wake-' + tag, data, opening + ['--sleep', '--wake'])
    assert woke['crash_notice'] == report.name and 'crash_recovery' in woke
    ack = tap(opened['crash_recovery']['ack'])
    done = run('ack-' + tag, data, opening + ack)
    assert done['crash_notice'] is None and 'crash_recovery' not in done
    restart = run('restart-' + tag, data)
    assert restart['crash_notice'] is None
    assert report.read_text().endswith('Synthetic retained crash evidence\n')
    run('settings-wake-' + tag, data, ['--sleep', '--wake'], 'settings/updates')

# Shipping source stays disabled while local previous-plan eligibility is independent.
data = sim.state(WORK / 'local-rollback', LIB)
plan = data / 'device/verso-redesign/update/previous/plan.txt'
plan.parent.mkdir(parents=True)
plan.write_text('verso-plan\t1\nidentity\tverso-redesign\nversion\t0.4.0\nfrom\t0.3.0\n')
for protocol, expected in [('0', None), ('4', '0.3.0')]:
    result = run('rollback-protocol-' + protocol, data, screen='settings/updates', env={'VERSO_LAUNCHER_PROTOCOL': protocol})
    assert result['overlay']['rollback'] == expected
    assert result['overlay']['service_available'] is False
plan.unlink()
result = run('rollback-no-candidate', data, screen='settings/updates', env={'VERSO_LAUNCHER_PROTOCOL': '4'})
assert result['overlay']['rollback'] is None

(OUT / 'runtime.json').write_text(json.dumps(receipt, indent=2) + '\n')
print(f"{len(receipt['cases'])} lifecycle cases passed")
