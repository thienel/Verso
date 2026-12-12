#!/usr/bin/env python3
"""I4.7 production-path receipts, isolated journals; only nine representative PNGs.
Additional health/navigation/goal/date cases emit structured receipts only.
"""
from pathlib import Path
import datetime,hashlib,json,shutil
import sim
OUT=sim.out_dir('verso-i47',clean=True,root='/private/tmp')
LIB=OUT/'Library';LIB.mkdir()
for name,title in [('a','The Quiet Harbour'),('b','Letters from the Lighthouse'),('c','An Atlas of Small Islands')]:
 (LIB/(name+'.md')).write_text('---\ntitle: '+title+'\nauthors: ["Ada North"]\n---\n\nAn original statistics verification text.\n')
BASE=sim.state(OUT/'base',settings={'setup_complete':True,'daily_reading_goal_mins':30})
report={'batch':'I4.7','binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'cases':[]}
KEEP={'63A','63B','63C','64A','64B','64C','65A','65B','65C'}
def run(name,steps=(),state=BASE,wide=False,checkpoints=None):
 png=OUT/(name+'.png');sim.run(png,[*steps,'--settle'],state,LIB,size=((1648,1236),300)if wide else((1236,1648),300),log=OUT/(name+'.log'),checkpoints=checkpoints)
 r=json.loads(png.with_suffix('.state.json').read_text());report['cases'].append({'name':name,'state':r})
 if name not in KEEP:png.unlink(missing_ok=True)
 return r
def logical(x,y,wide=False):return ['--tap',f'{round(x*1236/360)},{round(y*1236/360)}']
def tap(r):return ['--tap',f'{r[0]+r[2]//2},{r[1]+r[3]//2}']
def opening(wide=False):return logical(364 if wide else 244,23,wide)
def clone(name):p=OUT/('state-'+name);shutil.copytree(BASE,p);return p
run('scan')
index=json.loads((BASE/'library.json').read_text());ids={Path(b['path']).stem:b['id'] for b in index['books']}
today=datetime.date.today();monday=today-datetime.timedelta(days=today.weekday())
sessions=[]
for i,(date,book,mins)in enumerate([(datetime.date(2026,11,30),'a',25),(monday,'a',30),(monday+datetime.timedelta(days=1),'b',35),(today,'a',37),(today,'b',20),(today,'gone',15),(today,'a',10)]):
 start=int(datetime.datetime.combine(date,datetime.time(9+i,0),tzinfo=datetime.timezone.utc).timestamp());sessions.append(dict(id=i+1,book_id=ids.get(book,book),date=str(date),start=start,end=start+mins*60,tz_offset_mins=0,secs=mins*60,pages=mins,chars=0,timed_secs=0))
# Nineteen actual journal sessions for the representative Reading History pager.
for n in range(15):
 date=datetime.date(2026,11,n+1);start=int(datetime.datetime.combine(date,datetime.time(8,0),tzinfo=datetime.timezone.utc).timestamp())
 sessions.append(dict(id=8+n,book_id=ids['a'],date=str(date),start=start,end=start+600,tz_offset_mins=0,secs=600,pages=7,chars=0,timed_secs=0))
(BASE/'stats').mkdir(exist_ok=True)
(BASE/'stats/2026.json').write_text(json.dumps({'version':1,'sessions':sessions}))
records={ids['a']:{'title':'The Quiet Harbour','authors':'Ada North','finished':False,'finished_dates':['2026-11-30']},ids['b']:{'title':'Letters from the Lighthouse','authors':'Ada North','finished':True,'finished_dates':[str(today)]},'gone':{'title':'Retained Letters','authors':'M. Keeper','finished':False,'finished_dates':[]},'imported':{'title':'Earlier Atlas','authors':'R. Cartographer','finished':True,'finished_dates':[]}}
(BASE/'stats/books.json').write_text(json.dumps({'version':1,'seeded':True,'books':records}))
for wide in [False,True]:
 steps=opening(wide);r=run('63B'if wide else'63A',steps,wide=wide);assert r['screen']=='Statistics',r
 assert r['health']=='Complete',r
 expected=sum(s['secs']for s in sessions if datetime.date.fromisoformat(s['date'])>=monday)
 assert r['overview']['secs']==expected,(r,expected)
 assert sum(b['secs']for b in r['overview']['buckets'])==expected
 goal=run('63C'if not wide else'goal-wide',steps+tap(r['overview']['change_goal']),wide=wide);assert goal['overview']['picker']
 # Goal is applied by a real required preference write.
 step=goal['overview']['stepper'];changed=run('goal-written-'+str(wide),steps+tap(r['overview']['change_goal'])+logical(step[0]/(1236/360)+118,step[1]/(1236/360)+22),state=clone('goal-'+str(wide)),wide=wide)
 assert changed['goal']==45,changed
 for index,span in [(0,'Week'),(1,'Month'),(2,'Year'),(3,'AllTime')]:
  selected=run('span-'+str(wide)+'-'+span,steps+tap(r['overview']['selector'])+logical(15+330*(index+.5)/4 if not wide else 15+384*(index+.5)/4,111),wide=wide)
  assert selected['overview']['span']==span,selected
 tab=logical(447,180,True)if wide else logical(186,457)
 cal=run('calendar-current-'+str(wide),steps+tab,wide=wide)
 # Previous month is the six-week November 2026 fixture.
 month=run('64B'if wide else'64A',steps+tab+tap(cal['calendar']['prev']),wide=wide)
 assert month['calendar']['month']=='2026-11-01'and month['calendar']['rows']==6,month
 grid=month['calendar']['grid'];prev=month['calendar']['prev'];assert prev[1]>=grid[1]+grid[3]
 day=run('64C'if not wide else'day-wide',steps+tab+tap(cal['calendar']['view_day']),wide=wide);assert day['calendar']['detail']
 booktab=logical(447,224,True)if wide else logical(262,457)
 books=run('books-wide'if wide else'65A',steps+booktab,wide=wide);assert len(books['books']['books'])==4
 assert books['books']['list']['pages']==1,books
 finished=run('65B'if wide else'finished-portrait',steps+booktab+tap(books['books']['filter_rects'][1]),wide=wide);assert len(finished['books']['books'])==3,finished
 listrect=books['books']['list']['list'];rowtap=['--tap',f'{listrect[0]+30},{listrect[1]+30}']
 detail=run('65C'if not wide else'history-wide',steps+booktab+rowtap,wide=wide);assert detail['books']['selected']==ids['a'],detail
 # Tab changes preserve the open child and Close restores Home.
 restored=run('tab-restoration-'+str(wide),steps+booktab+rowtap+tab+booktab,wide=wide);assert restored['books']['selected']==ids['a']
 closed=run('close-'+str(wide),steps+booktab+rowtap+logical(458 if wide else 338,22),wide=wide);assert closed['screen']!='Statistics',closed
# Untimed retained/imported record opens history, keeps its removal status and
# does not infer time or expose a Reader opening action.
untimed=run('untimed-history',opening()+logical(262,457)+logical(60,365))
assert untimed['books']['selected']=='imported',untimed
assert next(b for b in untimed['books']['books']if b['id']=='imported')['secs']==0
# Required preference write fails on a real directory obstruction AFTER startup;
# Retry in the same production editor writes precisely the pending selection.
state=clone('goal-failure');r=run('goal-failure-layout',opening(),state)
marker=OUT/'goal-block';editor=opening()+tap(r['overview']['change_goal'])
# Layout is the same control geometry used in 63C above.
g=run('goal-failure-editor',editor,state);step=g['overview']['stepper']
minus=['--tap',f'{step[0]+step[2]-30},{step[1]+step[3]//2}']
def obstruct(_process):
 path=state/'settings.json';path.unlink();path.mkdir()
def repair(_process): (state/'settings.json').rmdir()
failed=run('goal-failed',editor+['--checkpoint',str(marker)]+minus,state,checkpoints={marker:obstruct})
assert failed['goal_failed']==45 and failed['goal']==45,failed
# Replay the failure and repair before the actual Retry target.
(state/'settings.json').rmdir();(state/'settings.json').write_bytes((BASE/'settings.json').read_bytes())
block=OUT/'goal-block-retry';fix=OUT/'goal-repair'
retried=run('goal-retried',editor+['--checkpoint',str(block)]+minus+['--checkpoint',str(fix)]+tap(failed['overview']['retry']),state,checkpoints={block:obstruct,fix:repair})
assert retried['goal_failed'] is None and retried['goal']==45,retried
assert json.loads((state/'settings.json').read_text())['daily_reading_goal_mins']==45
for value in [0,480]:
 state=clone('goal-state-'+str(value));settings=json.loads((state/'settings.json').read_text());settings['daily_reading_goal_mins']=value;(state/'settings.json').write_text(json.dumps(settings));r=run('goal-state-'+str(value),opening(),state);assert r['goal']==value
# Real malformed file -> partial; no user data touched.
partial=clone('partial');(partial/'stats/2025.json').write_text('broken')
r=run('partial',opening(),partial);assert r['health']=='Partial'and 'incomplete'in r['status']
unavailable=clone('unavailable');shutil.rmtree(unavailable/'stats');(unavailable/'stats').write_text('Unreadable history directory fixture')
r=run('unavailable',opening(),unavailable);assert r['health']=='Unavailable'
empty=clone('empty');(empty/'stats/2026.json').write_text(json.dumps({'version':1,'sessions':[]}));(empty/'stats/books.json').write_text(json.dumps({'version':1,'seeded':True,'books':{}}))
r=run('empty',opening(),empty);assert r['health']=='Complete'and r['overview']['secs']==0
# ST-R07: ordinary rows stay bounded with real long retained metadata in both orientations.
for wide in [False,True]:
 state=clone('long-refinement-'+str(wide));title='Long retained title '*100;author='Long creator '*100
 (state/'stats/books.json').write_text(json.dumps({'version':1,'seeded':True,'books':{'long':{'title':title,'authors':author,'finished':False,'finished_dates':[]}}}))
 session=dict(sessions[0]);session['book_id']='long'
 (state/'stats/2026.json').write_text(json.dumps({'version':1,'sessions':[session]}))
 tab=logical(447,224,True)if wide else logical(262,457)
 listed=run('long-list-'+str(wide),opening(wide)+tab,state,wide);assert listed['books']['books'][0]['title']==title;assert not listed['books']['list']['row_fit_error']
 box=listed['books']['list']['list'];detail=run('long-detail-'+str(wide),opening(wide)+tab+['--tap',f'{box[0]+30},{box[1]+30}'],state,wide);assert detail['books']['selected']=='long'
 assert json.loads((state/'stats/books.json').read_text())['books']['long']['authors']==author
assert report['binary_sha256']==hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()
(OUT/'evidence.json').write_text(json.dumps(report,indent=2));print('PASS',len(report['cases']),'production scenarios',OUT)
