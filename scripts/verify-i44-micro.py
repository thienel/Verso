from pathlib import Path
import sim
import os,sys,json
sys.path.insert(0,str(Path(__file__).resolve().parent))
os.environ['VERSO_I44_REFINEMENT']=str(sim.work_dir() / 'verso-i44-micro')
src=Path(__file__).with_name('verify-i44-refinement.py').read_text();exec(src[:src.index("if '--extra' not in")])
for wide in [False,True]:
 suffix='landscape' if wide else 'portrait'
 sel=run('selection-'+suffix,passage,wide);assert sel['overlay']=='selection'
 data=fixture('notes-'+suffix,wide=wide)
 # Equivalent canonical quotation/note lengths, in disposable records only.
 manifest=json.loads(next((data/'annotations').glob('book-*.json')).read_text())
 content=[('Methinks we have hugely mistaken this matter of Life and Death.','Ishmael’s quiet meditation beside the marble tablets in the Whaleman’s Chapel.'),('Yes, the world’s a ship on its passage out, and not a voyage complete; and the pulpit is its prow.',None),('The Sermon',None),('Yet what depths of the soul does Jonah’s deep sea-line sound! What a pregnant lesson to us is this prophet!','Father Mapple frames the voyage as a descent. Reread alongside the Jonah chapters before the Pequod sails.')]
 for id,(quote,note) in zip(manifest['records'],content):
  p=data/'annotations'/(id+'.json');a=json.loads(p.read_text());a['quotation']=quote;a['note']=note;p.write_text(json.dumps(a))
 listing=[*opening,*notes(wide)]
 st=run('notes-'+suffix,listing,wide,data);a=st['annotations'];assert a['mode']=='list'
 menu_steps=[*listing,*center(a['overflow'])];menu=run('overflow-'+suffix,menu_steps,wide,data);assert len(menu['annotations']['menu'])==2
 source=[*menu_steps,*center(menu['annotations']['menu'][0])];v=run('import-'+suffix,source,wide,data);assert v['annotations']['mode']=='import'
 kb=[*source,*tap(160,106)];k=run('import-keyboard-'+suffix,kb,wide,data);assert k['annotations']['keyboard']
 h=run('import-hidden-'+suffix,[*kb,'--edit','dismiss'],wide,data);assert not h['annotations']['keyboard']
 preview=run('preview-'+suffix,[*kb,*center(k['annotations']['primary'])],wide,data);assert not preview['annotations']['keyboard']
 filtered=run('filter-'+suffix,[*listing,*center(a['tabs'][2])],wide,data);assert filtered['annotations']['filter']==2 and filtered['presented']==st['presented']
 sw=run('swipe-'+suffix,[*listing,'--swipe','600,450,600,850'],wide,data);assert sw['annotations']['filter']==0 and sw['presented']==st['presented']
report['passed']=True;(OUT/'production.json').write_text(json.dumps(report,indent=2)+'\n');print('PASS',len(report['cases']),report['binary_sha256'])
