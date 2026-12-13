#!/usr/bin/env python3
"""Affected I4.8.C refinement regions; isolated production owners, no service simulation."""
import sys,json,hashlib,subprocess
from pathlib import Path
import sim
OUT=Path('/private/tmp/verso-i48c')
ROOT=Path('/private/tmp/verso-i48cr');ROOT.mkdir(exist_ok=True)
LIB=sim.books(ROOT/'Library','selection.epub')
DEFAULT=['dark_mode','orientation','connections','refresh']
NINE=DEFAULT+['wifi','bluetooth','ssh','transfer','sleep']
report={'source':subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip(),'binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'cases':[]}
def run(name,steps=(),wide=False,settings=None,device=None):
 st=sim.state(ROOT/('state-'+name),LIB,{'drawer_tiles':DEFAULT,'orientation':'landscape'if wide else'portrait',**(settings or {})})
 p=OUT/(name+'.png');sim.run(p,[*steps,'--settle'],st,LIB,size=((1080,1440),300),device=device,log=ROOT/(name+'.log'))
 r=json.loads(p.with_suffix('.state.json').read_text());report['cases'].append({'name':name,'state':r});return r,st
opening=lambda wide:['--swipe','720,10,720,700'if wide else'540,10,540,800']
def tap(r):x,y,w,h=r;return ['--tap',f'{x+w//2},{y+h//2}']
for wide in [False,True]:
 r,st=run('landscape'if wide else'portrait',opening(wide),wide)
 d=r['drawer'];assert next(t for t in d['tiles']if t['id']=='orientation')['detail']==('Landscape'if wide else'Portrait')
 for name,id in [('connections','connections'),('orientation','orientation')]:
  target=next(t['rect']for t in d['tiles']if t['id']==id)
  r,st=run(name+('-wide'if wide else''),opening(wide)+tap(target),wide)
  assert r['drawer']['child']==id
  if id=='orientation':
   for i,expected in enumerate((['portrait_flipped','landscape_flipped','portrait']if wide else['landscape','portrait_flipped','landscape_flipped'])):
    result,st=run('relative-'+str(wide)+'-'+str(i),opening(wide)+tap(target)+tap(r['drawer']['orientation_arrows'][i]),wide)
    assert result['drawer']is None
    assert json.loads((st/'settings.json').read_text())['orientation']==expected
run('maximum-dark',opening(True),True,{'drawer_tiles':NINE,'dark_mode':True})
# Sensors use real device capability; policy stays contextual, not a fixture timer.
r,st=run('sensor-owner',opening(False),device='oasis3')
target=next(t['rect']for t in r['drawer']['tiles']if t['id']=='orientation')
r,st=run('sensor-child',opening(False)+tap(target),device='oasis3')
(ROOT/'verification.json').write_text(json.dumps(report,indent=2)+'\n')
print('PASS:',len(report['cases']),'affected final-binary scenarios',report['binary_sha256'])
