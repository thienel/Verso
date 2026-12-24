#!/usr/bin/env python3
"""I4.6.F final production-binary receipts in disposable original Markdown fixtures.
Exactly two review sheets are assembled separately; extra cases retain JSON only.
"""
import hashlib,json,shutil
from pathlib import Path
import sim
OUT=sim.out_dir('verso-i46-finished',clean=True,root=sim.work_dir())
LIB=OUT/'Library';LIB.mkdir()
# Explicit source metadata, original text and no fabricated artwork or reading time.
for name,title,index,authors in [
 ('current','The Clockwork Garden','1',['Ada North with an exceptionally long verified creator credit','Bea West']),
 ('second','The Clockwork Garden and the Midnight Observatory','2',['Ada North with an exceptionally long verified creator credit']),
 ('third','The Clockwork Garden Beyond the Northern Gate','3',['Ada North with an exceptionally long verified creator credit']),
 ('author','A Walk Through the Quiet City','',['Bea West'])]:
 series='The Clockwork Garden' if index else ''
 (LIB/(name+'.md')).write_text('---\ntitle: '+title+'\nauthors: '+json.dumps(authors)+'\nseries: '+series+'\nseries_index: '+index+'\n---\n\n# '+title+'\n\nAn original, short verification story. The gardener closes the gate and goes home.\n')
BASE=sim.state(OUT/'base',settings={'setup_complete':True})
KEEP={'two-portrait','two-landscape','one-portrait','one-landscape','zero-generic','zero-all-finished'}
report={'batch':'I4.6.F','binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'cases':[]}

def run(name,steps=(),data=BASE,wide=False,keep=False,checkpoints=None):
 png=OUT/(name+'.png')
 sim.run(png,[*steps,'--settle'],data,LIB,size=((1648,1236),300) if wide else ((1236,1648),300),log=OUT/(name+'.log'),checkpoints=checkpoints)
 r=json.loads(png.with_suffix('.state.json').read_text());report['cases'].append({'name':name,'state':r})
 if not keep and name not in KEEP:png.unlink(missing_ok=True)
 return r

def tap(rect):return ['--tap',f'{rect[0]+rect[2]//2},{rect[1]+rect[3]//2}']
def clone(name):
 state=OUT/('state-'+name);shutil.copytree(BASE,state);return state
run('scan')
index=json.loads((BASE/'library.json').read_text());books={Path(b['path']).stem:b for b in index['books']}
assert len(books)==4
(BASE/'books').mkdir(exist_ok=True)
(BASE/'books'/(books['current']['id']+'.json')).write_text(json.dumps({'stats':{'read_secs':51600}}))
OPEN=['--book',books['current']['path'],*(['--key','next']*16),'--settle','--settle']
for wide in [False,True]:
 state=clone('two-'+str(wide))
 r=run('two-landscape' if wide else 'two-portrait',OPEN,state,wide)
 f=r['finished_v2'];assert r['overlay']=='finished' and len(f['recommendations'])==2 and len(f['shortcuts'])==3,f
 assert [b['id'] for b in f['recommendations']]==[books['second']['id'],books['third']['id']]
 assert f['numbered'] and f['current_number']==1 and [b['number'] for b in f['recommendations']]==[2,3]
 for shortcut in f['shortcuts']:
  fresh=clone('nav-'+str(wide)+'-'+shortcut['destination'].split('(')[0])
  saved=json.loads((fresh/'settings.json').read_text());saved.update(library_sort='title',library_view='list');(fresh/'settings.json').write_text(json.dumps(saved))
  saved_nav={'browse':'genres','group':'saved-unmatched-genre','group_pages':{'Genres':2}}
  (fresh/'library-navigation.json').write_text(json.dumps(saved_nav))
  before_settings=(fresh/'settings.json').read_bytes();before_nav=(fresh/'library-navigation.json').read_bytes()
  dest=run('shortcut-'+str(wide)+'-'+shortcut['destination'].split('(')[0],OPEN+tap(shortcut['rect']),fresh,wide)
  assert dest['screen']=='Library' and dest['library']['temporary_reveal']
  assert (fresh/'library-navigation.json').read_bytes()==before_nav
  after=json.loads((fresh/'settings.json').read_text());assert after['library_sort']=='title' and after['library_view']=='list'
  assert json.loads((fresh/'books'/(books['current']['id']+'.json')).read_text())['finished']
 # Direct open uses the card's actual production target.
 fresh=clone('direct-'+str(wide));opened=run('direct-'+str(wide),OPEN+tap(f['recommendations'][0]['rect']),fresh,wide)
 assert opened['screen']=='Reader' and opened['book']==books['second']['id'] and opened['overlay']!='finished'
 assert json.loads((fresh/'books'/(books['current']['id']+'.json')).read_text())['finished']
 # One card: other series + author fallback genuinely Finished, not replaced slots.
 one=clone('one-'+str(wide))
 (one/'books').mkdir(exist_ok=True)
 for name in ['third','author']:(one/'books'/(books[name]['id']+'.json')).write_text(json.dumps({'finished':True}))
 one_r=run('one-landscape' if wide else 'one-portrait',OPEN,one,wide)
 assert len(one_r['finished_v2']['recommendations'])==1
 if wide:assert one_r['finished_v2']['footer']==f['footer']
# Complete, nonempty watched-Library proof versus generic zero (DNF blocks proof).
for complete in [False,True]:
 state=clone('zero-'+str(complete));(state/'books').mkdir(exist_ok=True)
 for name in ['second','third','author']:
  saved={'finished':True} if complete or name!='author' else {'did_not_finish':True}
  (state/'books'/(books[name]['id']+'.json')).write_text(json.dumps(saved))
 r=run('zero-all-finished' if complete else 'zero-generic',OPEN,state)
 f=r['finished_v2'];assert not f['recommendations'] and not f['shortcuts'] and f['all_finished']==complete,f
# Undo and outside dismissal keep their separate status semantics.
for undo in [False,True]:
 state=clone('dismiss-'+str(undo));r=run('dismiss-seed-'+str(undo),OPEN,state)
 action=tap(r['finished_v2']['undo']) if undo else ['--tap','20,20']
 r=run('undo' if undo else 'dismiss',OPEN+action,state)
 assert r['overlay']=='none'
 saved=json.loads((state/'books'/(books['current']['id']+'.json')).read_text());assert saved['finished']!=undo
assert report['binary_sha256']==hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()
(OUT/'evidence.json').write_text(json.dumps(report,indent=2));print('PASS',len(report['cases']),'production Finished scenarios',OUT)
