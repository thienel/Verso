#!/usr/bin/env python3
"""Affected I4.6.B production paths only; reuse isolated baseline source/state."""
import hashlib, json
from pathlib import Path
import sim
out=Path('/private/tmp/verso-i46-home'); state=out/'state'; library=out/'Library'
report={'binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'cases':[]}
def run(name,steps=(),wide=False,data=state):
 p=out/(name+'.png');sim.run(p,[*steps,'--settle'],data,library,size=((1648,1236),300) if wide else ((1236,1648),300),log=out/(name+'.log'))
 r=json.loads(p.with_suffix('.state.json').read_text());report['cases'].append({'name':name,'state':r});return r
base=run('micro-home')
r=base['navigation']['library'];lib=run('micro-library',sim.tap((r[0]+r[2]//2,r[1]+r[3]//2)));assert lib['screen'] != 'Home'
assert lib['navigation']['home']==base['navigation']['home'] and lib['navigation']['library']==base['navigation']['library']
for wide,name in [(False,'home-portrait-page2'),(True,'home-landscape-page2')]:
 before=run('micro-wide' if wide else 'micro-portrait',wide=wide)
 x,y,w,h=before['home']['body'];after=run(name,['--swipe',f'{x+w*3//4},{y+100},{x+w//4},{y+100}'],wide)
 assert after['home']['page']==2 and before['navigation']==after['navigation']
cover=base['home']['featured']['cover'];at=(cover[0]+cover[2]//2,cover[1]+cover[3]//2)
steps=['--long-press',f'{at[0]},{at[1]}'];menu=run('book-menu',steps)
actions={a['label']:a['rect'] for a in menu['book_menu']['actions']}
r=actions['Synopsis'];synsteps=steps+sim.tap((r[0]+r[2]//2,r[1]+r[3]//2))
syn=run('synopsis',synsteps);x,y,w,h=syn['synopsis']['body']
second=run('micro-synopsis-page2',synsteps+['--swipe',f'{x+w*3//4},{y+h//2},{x+w//4},{y+h//2}'])
assert syn['synopsis']['pages']>1 and second['synopsis']['page']==2
wide=run('micro-wide-base',wide=True);c=wide['home']['featured']['cover'];ws=['--long-press',f'{c[0]+c[2]//2},{c[1]+c[3]//2}'];m=run('micro-wide-menu',ws,True)
a=next(a['rect'] for a in m['book_menu']['actions'] if a['label']=='Synopsis');ws+=sim.tap((a[0]+a[2]//2,a[1]+a[3]//2));s=run('micro-wide-synopsis',ws,True)
x,y,w,h=s['synopsis']['body'];r=run('micro-wide-synopsis-page2',ws+['--swipe',f'{x+w*3//4},{y+h//2},{x+w//4},{y+h//2}'],True);assert r['synopsis']['page']==2
settings=json.loads((state/'settings.json').read_text());old=settings.copy();settings['home_recent_books']=False
try:
 (state/'settings.json').write_text(json.dumps(settings));run('home-hidden')
finally:(state/'settings.json').write_text(json.dumps(old))
run('home-metadata',data=out/'metadata-state')
(out/'micro-verification.json').write_text(json.dumps(report,indent=2));print('PASS',len(report['cases']),report['binary_sha256'])
