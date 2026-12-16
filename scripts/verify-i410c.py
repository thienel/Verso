#!/usr/bin/env python3
"""C shipping-binary checks on disposable host roots; no release installation."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import sim

sim.VERSO = Path(os.environ.get('VERSO_C_BINARY', sim.ROOT / 'target/release/verso'))
OUT = Path(os.environ.get('VERSO_C_EVIDENCE', sim.ROOT.parent / 'Verso Reader Redesign/specs/downloads-updates-c/runtime'))
OUT.mkdir(parents=True, exist_ok=True)
WORK = Path(tempfile.mkdtemp(prefix='verso-c-runtime-', dir='/private/tmp'))
LIB = sim.books(WORK / 'Library', 'selection.epub')
receipt = {'source': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=sim.ROOT, text=True).strip(),
           'binary_sha256': hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(), 'cases': [],
           'boundary': 'Shipping desktop binary, synthetic metadata and disposable host storage only. No enabled update source, artifact install, device or power-loss claim.'}


def state(name, landscape=False):
    return sim.state(WORK / name, LIB, {'orientation': 'landscape' if landscape else 'portrait', 'future_c': {'kept': 37}})


def run(name, data, screen='settings/updates', steps=(), keep=False, env=None):
    png = OUT / (name + '.png')
    sim.run(png, [*steps, '--settle'], data, LIB, size=((1080, 1440), 300), screen=screen,
            env={'VERSO_UPDATE_URL': 'http://127.0.0.1:1/never-enabled.json', 'VERSO_LAUNCHER_PROTOCOL': '4', **(env or {})}, log=OUT / (name + '.log'))
    actual = json.loads(png.with_suffix('.state.json').read_text())
    receipt['cases'].append({'name': name, 'state': actual})
    if not keep:
        png.unlink()
    png.with_suffix('.state.json').unlink()
    return actual


def tap(rect):
    return ['--tap', f"{rect['x'] + rect['w']//2},{rect['y'] + rect['h']//2}"]


for wide in (False, True):
    data = state('disabled-' + str(wide), wide)
    result = run('updates-' + str(wide), data, keep=not wide)
    assert not result['overlay']['service_available'] and not result['overlay']['checking']
    assert not any(r['id'] == 'go_back' for r in result['rows'])
    assert not (data / 'device/verso-redesign/update/staged').exists()

manifest = json.loads((sim.ROOT / 'crates/verso-update/testdata/latest.json').read_text())
component = next(c for c in manifest['components'] if c['id'] == 'fonts')
data = state('cached-local-module', True)
record = data / 'device/verso-redesign'
(record / 'update').mkdir(parents=True)
(record / 'installed.json').write_text(json.dumps({'format': 1, 'version': '0.3.0', 'dev': False, 'components': [{'id': component['id'], 'hash': component['hash'], 'install': component['install'], 'files': [f['path'] for f in component['files']]}]}))
(record / 'update/state.json').write_text(json.dumps({'modules': [{'id': component['id'], 'name': 'Synthetic local fonts', 'description': component['description'], 'download': component['archive']['size'], 'unpacked': sum(f['size'] for f in component['files']), 'min_app': component['min_app'], 'hash': component['hash'], 'install': component['install']}]}))
before = {str(p.relative_to(record)): p.read_bytes() for p in record.rglob('*') if p.is_file()}
result = run('local-inventory', data, 'downloads')
assert len(result['modules']) == 1 and result['modules'][0]['state'] == 'Installed'
assert not result['modules'][0]['action_enabled'] and not result['service_available']
steps = tap(result['modules'][0]['action'])
blocked = run('local-module-disabled', data, 'downloads', steps, keep=True)
assert blocked['confirmation'] is None and not blocked['modules'][0]['action_enabled']
assert 'unavailable in this development build' in blocked['status']
run('repeated-disabled-action-does-not-stage', data, 'downloads', steps + steps)
after = {str(p.relative_to(record)): p.read_bytes() for p in record.rglob('*') if p.is_file()}
assert all(after[name] == content for name, content in before.items())
# Incumbent startup may remember built-in notes; it is independent of module admission.
assert set(after) - set(before) <= {'update/seen-version'}
assert not (record / 'update/staged').exists()

for name, relative, content in [('bad-install', 'installed.json', b'{broken'), ('newer-state', 'update/state.json', b'{"format":99,"skipped":["0.5.0"]}')]:
    data = state(name)
    target = data / 'device/verso-redesign' / relative
    target.parent.mkdir(parents=True)
    target.write_bytes(content)
    for restart in range(2):
        result = run(name + '-' + str(restart), data, keep=name == 'bad-install' and restart == 0)
        note = next(r for r in result['rows'] if r['id'] == 'check_note')
        assert 'read' in note['note'].lower() and target.read_bytes() == content
    assert json.loads((data / 'settings.json').read_text())['future_c'] == {'kept': 37}

# A genuine startup notice comes only from the synthetic launcher result record.
data = state('rollback-notice')
record = data / 'device/verso-redesign/update/rollback.json'
record.parent.mkdir(parents=True)
record.write_text(json.dumps({'format': 1, 'from': '0.5.0', 'to': '0.4.0', 'reason': 'hang', 'log': ['synthetic failed start']}))
result = run('rollback-owner-result', data, keep=True, env={'RUST_LOG': 'info'})
assert record.exists()
# App capture_state describes the underlying screen. Use the incumbent actual
# presented-screen log (and retained image) for a startup notice above it.
assert 'screen: RollbackNotice' in (OUT / 'rollback-owner-result.log').read_text()
receipt['preservation'] = 'Cached module records, malformed/newer records and unknown Settings field retained; no stage created by disabled controls.'
(OUT / 'runtime.json').write_text(json.dumps(receipt, indent=2) + '\n')
print(json.dumps({'cases': len(receipt['cases']), 'output': str(OUT)}))
