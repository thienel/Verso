#!/usr/bin/env python3
"""I4.2 production Reader evidence on disposable EPUB/PDF/CBZ/CBT copies.

Assert the after-present capture sidecar before accepting any review image. Reuse
sim.py and its filesystem checkpoints; never modify source books or real data.
"""
import hashlib
import json
import os
from pathlib import Path
import shutil
import sys
import sim
from PIL import Image, ImageDraw

OUT = Path(os.environ.get('VERSO_I42_OUT', '/private/tmp/verso-i42/evidence'))
OUT.mkdir(parents=True, exist_ok=True)
(OUT/'tmp').mkdir(exist_ok=True)
CORRECTION = '--save-correction-only' in sys.argv
sha = lambda p: hashlib.sha256(Path(p).read_bytes()).hexdigest()
REPORT = {'native_base':'f57a7ed0','specs_base':'9469f1e','binary_sha256':sha(sim.VERSO),
          'fixtures':{},'sessions':[],'assertions':{},'sheets':[]}

REUSE=any(flag in sys.argv for flag in ['--recovery-only','--failure-only','--review-only','--fixed-only'])
if REUSE:
    REPORT=json.loads((OUT/'verification.json').read_text())
    previous_binary=REPORT['binary_sha256']
    for session in REPORT['sessions']: session.setdefault('binary_sha256',previous_binary)
    REPORT['binary_sha256']=sha(sim.VERSO)
    REPORT['sessions']=list({case['name']:case for case in REPORT['sessions']}.values())

def save():
    REPORT['unique_scenario_count']=len({case['name'] for case in REPORT['sessions']})
    (OUT/'verification.json').write_text(json.dumps(REPORT, indent=2)+'\n')

def copies(name, *fixtures):
    folder=OUT/'fixtures'/name
    folder.mkdir(parents=True,exist_ok=True)
    for fixture in fixtures:
        shutil.copy2(sim.FIXTURES/fixture,folder/fixture)
        REPORT['fixtures'][fixture]=sha(sim.FIXTURES/fixture)
        assert sha(folder/fixture)==REPORT['fixtures'][fixture]
    return folder

EPUB=copies('epub','reader.epub')
if not CORRECTION:
    PDF=copies('pdf','columns.pdf','text.pdf','image.pdf','locked.pdf','truncated.pdf')
    COMIC=copies('comic','comic.cbz','comic.cbt')
    SERIES=copies('series','reader.epub','selection.epub')
P=sim.Screen(*sim.DEVICES['pw5'])
series_open=['--settle',*P.open_book(),'--settle']

def fresh(name,folder=EPUB,wide=False,values=None):
    return sim.state(OUT/'state'/name,folder,{'orientation':'landscape' if wide else 'portrait',
        'koreader_progress':False,'drawer_tiles':['orientation','dark_mode','settings'],
        'typography':{'book_styles':False,'book_margins':False,'alignment':'justify','paragraphs':'indented',
                      'paragraphs_none':True,'remembered_paragraphs':{'indent':False,'spaced':False}},
        **(values or {})})

def tap(x,y): return ['--tap',f'{round(x*1236/360)},{round(y*1648/480)}']
def opening(folder=EPUB,fixture='reader.epub'): return ['--book',str(folder/fixture),'--settle']
def menu(wide=False): return tap(180,180 if wide else 240)
# Both orientations have the same uniform scale on PW5.
def layout_steps(wide=False): return [*menu(wide),*tap(*((372,180) if wide else (111,452)))]
def view_steps(wide=False): return [*menu(wide),*tap(*((372,340) if wide else (326,452)))]
def close_layout(wide=False):return tap(454 if wide else 334,18 if wide else 22)
def jump(n):return [*menu(),*tap(28,378),'--edit','clear','--text',str(n),'--edit','submit','--settle',*tap(8,150),'--settle']

def run(name,data,steps,folder=EPUB,check=None,checkpoints=None,codes=(0,),device='pw5'):
    png=OUT/f'{name}.png'
    png.unlink(missing_ok=True)
    png.with_suffix('.state.json').unlink(missing_ok=True)
    for marker in (checkpoints or {}): Path(marker).unlink(missing_ok=True)
    sim.run(png,steps,data,folder,device=device,checkpoints=checkpoints,codes=codes,log=OUT/f'{name}.log',
        env={'XDG_DATA_HOME':str(data/'xdg'),'TMPDIR':str(OUT/'tmp'),'VERSO_CACHE':str(data/'cache'),
             'VERSO_SIM_LIGHT':'none'})
    state=json.loads(png.with_suffix('.state.json').read_text())
    if check:check(state)
    REPORT['sessions']=[case for case in REPORT['sessions'] if case['name']!=name]
    REPORT['sessions'].append({'name':name,'state':state,'png_sha256':sha(png),'steps':steps,'verified_exit_codes':codes,'binary_sha256':sha(sim.VERSO)})
    save()
    print(name,'passed',flush=True)
    return state,png

def expect(state,**wanted):
    for key,value in wanted.items():assert state[key]==value,(key,state.get(key),value)

def record(data):
    paths=list((data/'books').glob('*.json'))
    assert len(paths)==1,paths
    return paths[0],json.loads(paths[0].read_text())

def review():
    barland=OUT/'bars-landscape.png'
    finishland=OUT/'finished-landscape.png'
    # Additional materially different landscape compositions, using the same
    # production open/menu paths and effective-state assertions.
    for fixture,folder in [('columns.pdf',PDF),('comic.cbz',COMIC)]:
        key=fixture.replace('.','-');d=fresh(key,folder)
        a,_=run(key+'-view',d,[*opening(folder,fixture),*view_steps(),*tap(300,292),*tap(320,357),*tap(325,399),'--settle'],folder)
        assert a['pdf']['view']=='columns' and not a['pdf']['crop'] and a['pdf']['contrast']==1
    fw=fresh('pdf-landscape',PDF,wide=True)
    a,_=run('pdf-landscape',fw,[*opening(PDF,'columns.pdf'),*view_steps(True),*tap(336,94),'--settle'],PDF)
    assert a['pdf']['view']=='width' and a['overlay']=='view'
    if '--fixed-only' not in sys.argv:
        bp=fresh('bar-picker')
        a,_=run('bar-picker',bp,[*opening(),*layout_steps(),*tap(205,88),*tap(60,365),*tap(260,448)])
        assert a['draft']['picker']==1 and a['draft']['selected']==[1,0]
        portrait=fresh('layout-portrait')
        run('layout-portrait',portrait,[*opening(),*layout_steps()],check=lambda s:expect(s,overlay='layout'))
        finish=fresh('finished',SERIES)
        base,_=run('finish-baseline',finish,series_open,SERIES)
        a,_=run('finished',finish,[*series_open,*jump(base['pages']),'--key','next','--settle'],SERIES)
        expect(a,overlay='finished',finished=True)
        assert a['next_book'] is not None
        layout_data=fresh('layout-landscape',wide=True)
        run('layout-landscape',layout_data,[*opening(),*layout_steps(True)],check=lambda s:expect(s,overlay='layout'))
        d=fresh('bars-landscape',wide=True)
        a,barland=run('bars-landscape',d,[*opening(),*layout_steps(True),*tap(290,71),*tap(440,122),*tap(420,160),*tap(384,328)])
        assert a['draft']['child'] and a['draft']['selected']==[0,2] and a['draft']['picker']==3
        d=fresh('finished-landscape',SERIES,wide=True)
        sw=sim.Screen(1648,1236,300)
        op=['--settle',*sw.open_book(),'--settle']
        base,_=run('finish-landscape-baseline',d,op,SERIES)
        seek=[*menu(True),*tap(280,53),'--edit','clear','--text',str(base['pages']),'--edit','submit','--settle',*tap(8,180),'--settle']
        a,finishland=run('finished-landscape',d,[*op,*seek,'--key','next','--settle'],SERIES)
        expect(a,overlay='finished',finished=True)
        assert a['next_book'] is not None
        REPORT['assertions']['landscape_picker_and_finished_compositions']=True
    canonical=sim.ROOT.parent/'Verso Reader Redesign/artifacts/v6.3-checkpoint/after'
    def ref(name): return canonical/(name+'.png')
    def native(name): return OUT/(name+'.png')
    def sheet(name,items):
        images=[]
        for caption,path in items:
            im=Image.open(path).convert('RGB')
            im=im.resize((480,360) if im.width>im.height else (360,480),Image.Resampling.LANCZOS)
            images.append((caption,im,path))
        out=Image.new('RGB',(sum(im.width+16 for _,im,_ in images)+16,max(im.height for _,im,_ in images)+52),'#eeeeee')
        draw=ImageDraw.Draw(out);x=16
        for caption,im,_ in images:
            draw.text((x,10),caption,fill='black');out.paste(im,(x,36));x+=im.width+16
        path=OUT/(name+'.png');out.save(path)
        REPORT['sheets'].append({'name':name,'sha256':sha(path),'inputs':[{'caption':c,'path':str(p),'sha256':sha(p)} for c,_,p in images]})
    REPORT['sheets']=[]
    sheet('layout-comparison',[('Frozen 05A',ref('05A')),('Native: Side selected, 2/2/3 mm',native('layout-portrait')),('Frozen 11A',ref('11A')),('Native landscape: D03',native('layout-landscape'))])
    sheet('bars-comparison',[('Frozen 14A: Bottom / Left',ref('14A')),('Native: Bottom / Left, page 1',native('bar-picker')),('Frozen 14B: Top / Right',ref('14B')),('Native: Top / Right, page 3',barland)])
    sheet('fixed-comparison',[('Frozen 17A: Page, crop On, 0',ref('17A')),('Native PDF: Columns, crop Off, +1',native('columns-pdf-view')),('Frozen 17B: Width',ref('17B')),('Native PDF landscape: Width',native('pdf-landscape')),('Native CBZ: Columns, Off, +1',native('comic-cbz-view'))])
    sheet('lifecycle-comparison',[('Frozen 23A',ref('23A')),('Native: Finished, Next available',native('finished')),('Native: Finished landscape',finishland),('Frozen 24B',ref('24B')),('Native: required Home save failed',native('save-home-failed'))])
    sheet('failure-comparison',[('Frozen 21A: open failure',ref('21A')),('Native: damaged PDF',native('truncated.pdf-failure')),('Native: password PDF',native('locked.pdf-failure'))])
    assert len(REPORT['sheets'])==5
    save()

if '--review-only' in sys.argv or '--fixed-only' in sys.argv:
    review()
    sys.exit(0)

if not REUSE and not CORRECTION:
    # Frozen Page Layout and D03: unapplied capture, then durable Apply/restart.
    data=fresh('layout-portrait')
    a,pa=run('layout-portrait',data,[*opening(),*layout_steps()],check=lambda s:expect(s,overlay='layout'))
    assert a['draft']['margin']==2 and a['draft']['layout']['margins']=={'top':2,'bottom':2,'sides':3}
    assert not a['typography']['book_margins'] and a['typography']['paragraphs_none']
    a,_=run('layout-apply',data,[*opening(),*layout_steps(),*tap(325,446),*close_layout(),'--settle'])
    assert a['layout']['margins']['sides']==4 and not a['typography']['book_margins']
    anchor=a['presented']['position']
    a,_=run('layout-restart',data,opening())
    assert a['layout']['margins']['sides']==4 and a['presented']['position']==anchor
    # Reset restores only margins and does not enable R05 or undo bar/progress choices.
    a,_=run('layout-reset',data,[*opening(),*layout_steps(),*tap(325,88),*tap(314,264),*close_layout(),'--settle'])
    assert a['layout']['margins']=={'top':2,'bottom':2,'sides':3}
    assert a['layout']['top']['on']==False and a['layout']['bottom']['on']==False
    assert not a['typography']['book_margins'] and a['typography']['paragraphs_none']
    REPORT['assertions']['D03_apply_restart_reset_independent_R05']=True
    wide=fresh('layout-landscape',wide=True)
    b,pb=run('layout-landscape',wide,[*opening(),*layout_steps(True)],check=lambda s:expect(s,overlay='layout'))
    assert b['draft']['margin']==2
    # Child selection and replacement picker, no live engine relayout before Apply.
    bars=fresh('bar-picker')
    a,pc=run('bar-picker',bars,[*opening(),*layout_steps(),*tap(205,88),*tap(60,365),*tap(260,448)],check=lambda s:expect(s,overlay='layout'))
    assert a['draft']['child'] and a['draft']['selected']==[1,0] and a['draft']['picker']==1
    assert a['generation']==1 and a['draft']['layout']==a['layout']
    # Return one level, disable selected bar, and master fallback across restart.
    a,_=run('bar-apply',bars,[*opening(),*layout_steps(),*tap(205,88),*tap(60,365),*tap(260,448),*tap(180,100),
                             *tap(325,330),*close_layout(),*close_layout(),'--settle'])
    assert not a['layout']['bottom']['on']
    REPORT['assertions']['shared_draft_child_picker_consumed_dismissal']=True
    # Content choice changes only its slot and uses the existing durable settings path.
    choice=fresh('bar-choice')
    a,_=run('bar-choice',choice,[*opening(),*layout_steps(),*tap(205,88),*tap(60,365),*tap(260,448),*tap(70,257),*close_layout(),*close_layout(),'--settle'])
    assert a['layout']['bottom']['slots'][0] is None and a['generation']==1
    memory=fresh('bar-memory',values={'page_layout':{'top':{'on':True},'bottom':{'on':False},'progress':'top'}})
    a,_=run('bar-memory-hide',memory,[*opening(),*layout_steps(),*tap(325,88),*tap(325,126),*close_layout(),'--settle'])
    assert not a['layout']['top']['on'] and not a['layout']['bottom']['on'] and a['layout']['progress']=='off'
    a,_=run('bar-memory-restore',memory,[*opening(),*layout_steps(),*tap(325,88),*tap(325,126),*close_layout(),'--settle'])
    assert a['layout']['top']['on'] and not a['layout']['bottom']['on'] and a['layout']['progress']=='top'
    REPORT['assertions']['content_choice_last_visible_and_progress_memory_restart']=True
    # PDF/comic View controls through actual toolbar, document pages and parts.
    fixed_images=[]
    for fixture,folder,searchable in [('columns.pdf',PDF,True),('image.pdf',PDF,False),('comic.cbz',COMIC,False),('comic.cbt',COMIC,False)]:
        key=fixture.replace('.','-');d=fresh(key,folder)
        marker_menu=OUT/(key+'-menu.ready')
        def check_menu(_,key=key,searchable=searchable):
            current=json.loads((OUT/(key+'-view.state.json')).read_text())
            assert current['overlay']=='menu'
            assert ('Search' in current['actions'])==searchable
            assert ('Contents' in current['actions'])==current['has_outline']
            REPORT['assertions'][key+'_supported_actions']=current['actions']
        a,p=run(key+'-view',d,[*opening(folder,fixture),*menu(),'--checkpoint',str(marker_menu),*tap(326,452),*tap(300,292),*tap(320,357),*tap(325,399),'--settle'],folder,check=lambda s:expect(s,overlay='view',searchable=searchable),checkpoints={marker_menu:check_menu})
        assert a['pdf']['view']=='columns' and not a['pdf']['crop'] and a['pdf']['contrast']==1
        count=a['pages'];page=a['presented']['page']
        a,_=run(key+'-parts',d,[*opening(folder,fixture),'--key','next','--settle'],folder)
        assert a['pdf']['view']=='columns' and a['pdf']['contrast']==1 and a['pages']==count
        assert a['presented']['page']==page and a['presented']['part']>0
        if fixture in ['columns.pdf','comic.cbz']:fixed_images.append((fixture,p))
    REPORT['assertions']['PDF_CBZ_CBT_supported_view_crop_contrast_parts_restart']=True
    fw=fresh('pdf-landscape',PDF,wide=True)
    a,pd=run('pdf-landscape',fw,[*opening(PDF,'columns.pdf'),*view_steps(True),*tap(336,94),'--settle'],PDF,check=lambda s:expect(s,overlay='view'))
    assert a['pdf']['view']=='width'
    # Finish via a production numeric jump; undo is a status reversal, never a seek.
    f=fresh('finished',SERIES)
    base,_=run('finish-baseline',f,series_open,SERIES)
    last=base['pages']
    a,pe=run('finished',f,[*series_open,*jump(last),'--key','next','--settle'],SERIES,check=lambda s:expect(s,overlay='finished',finished=True))
    assert a['next_book'] is not None
    final_position=a['presented']['position']
    a,_=run('finish-undo',f,[*series_open,'--key','next',*tap(68,450),'--settle'],SERIES)
    assert not a['finished'] and a['presented']['position']==final_position
    REPORT['assertions']['finish_undo_preserves_position']=True
    # A failed required Finish/Next status save retains the exact next destination.
    # Only the existing authoritative book-record temporary path is blocked.
    n=fresh('next-retry',SERIES)
    base,_=run('next-baseline',n,series_open,SERIES)
    source_id=base['book'];source=n/'books'/(source_id+'.json');next_block=Path(str(source)+'.tmp')
    next_observed={}
    def next_inject(_):next_block.mkdir()
    def next_failed(_):
        state=json.loads((OUT/'next-retry.state.json').read_text());expect(state,recovery='next',overlay='finished')
        next_observed.update(state)
        REPORT['next_retry_observation']=state
        assert state['next_book'] and state['finished']
        next_block.rmdir()
    mi=OUT/'next-inject.ready';mf=OUT/'next-failed.ready'
    a,_=run('next-retry',n,[*series_open,*jump(base['pages']),'--checkpoint',str(mi),'--key','next','--settle',*tap(90,450),*tap(300,450),'--settle','--checkpoint',str(mf),*tap(270,450),'--settle'],SERIES,checkpoints={mi:next_inject,mf:next_failed})
    assert a['book']==next_observed['next_book'] and a['book']!=source_id
    assert json.loads(source.read_text())['finished']
    REPORT['assertions']['finish_next_required_save_failure_retry_exact_destination']=True
    # Draft, picker and fixed-view orientation use real App/Books rebuild paths.
    rtap=lambda x,y:['--tap',f'{round(x*1860/360)},{round(y*2480/480)}']
    rlayout=[*rtap(180,240),*rtap(111,452)]
    rview=[*rtap(180,240),*rtap(326,452)]
    rot=fresh('draft-rotation',values={'auto_rotate':True})
    a,pr=run('draft-rotation',rot,[*opening(),*rlayout,*rtap(325,446),*rtap(205,88),*rtap(60,365),*rtap(260,448),'--turn','landscape','--settle'],check=lambda s:expect(s,overlay='layout'),device='scribe')
    assert Image.open(pr).size==(2480,1860)
    assert a['draft']['layout']['margins']['sides']==4 and a['layout']['margins']['sides']==3
    assert a['draft']['picker']==1 and a['draft']['selected']==[1,0] and a['draft']['child']
    REPORT['assertions']['unapplied_shared_draft_picker_orientation_restore']=True
    vr=fresh('view-rotation',PDF,values={'auto_rotate':True})
    a,_=run('view-rotation',vr,[*opening(PDF,'columns.pdf'),*rview,*rtap(300,292),'--settle','--turn','landscape','--settle'],PDF,check=lambda s:expect(s,overlay='view'),device='scribe')
    assert a['viewport']==[2480,1860]
    assert a['pdf']['view']=='columns' and a['presented']['page']==0
    REPORT['assertions']['fixed_view_orientation_restore']=True
if '--failure-only' not in sys.argv:
    # Required authoritative-write failure: prior record stays intact, Home is
    # retained across a failed Retry, Stay preserves context, then repair + Retry closes.
    fail=fresh('required-save')
    base,_=run('save-baseline',fail,opening())
    path,before=record(fail);block=Path(str(path)+'.tmp');observed={}
    marker=lambda n:OUT/(n+'.ready')
    def snap(n):
        value=json.loads((OUT/'save-recovery.state.json').read_text())
        observed[n]=value
        REPORT.setdefault('recovery_observations',{})[n]=value
        (OUT/(n+'.state.json')).write_text(json.dumps(value,indent=2)+'\n')
        shutil.copy2(OUT/'save-recovery.png',OUT/(n+'.png'))
        return value
    def inject(_):block.mkdir()
    def failed(n):
        def check(_):
            state=snap(n);expect(state,recovery='home',unsaved=True)
            assert json.loads(path.read_text())['position']==before['position']
            assert state['presented']['position']!=before['position']
        return check
    def stayed(_):
        state=snap('save-stay');expect(state,recovery=None,unsaved=True)
        assert state['presented']==observed['save-home-failed']['presented']
    def reading(_):
        state=snap('save-reading-failed');expect(state,recovery='reading',unsaved=True)
    def quit_failed(_):
        state=snap('save-quit-failed');expect(state,recovery='barrier',unsaved=True)
        assert state['presented']==observed['save-reading-failed']['presented']
    def reopened(_):
        state=snap('save-reopened');expect(state,recovery='reading',unsaved=True)
        assert state['presented']==observed['save-home-failed']['presented']
    def repair(_):
        failed('save-repeated-retry')(_);block.rmdir()
    home=['--swipe','618,5,618,500','--settle',*tap(26,20),'--settle']
    steps=[*opening(),'--checkpoint',str(marker('save-inject')),'--key','next','--settle',
           '--checkpoint',str(marker('save-reading-failed')),*tap(90,450),'--settle',
           '--quit','--settle','--checkpoint',str(marker('save-quit-failed')),*tap(90,450),'--settle',
           *home,'--checkpoint',str(marker('save-home-failed')),*tap(270,450),'--settle',
           '--checkpoint',str(marker('save-retry-failed')),*tap(90,450),'--settle',
           '--checkpoint',str(marker('save-stayed')),*tap(180,470),'--settle',
           '--checkpoint',str(marker('save-reopened')),*tap(90,450),'--settle',
           *home,'--checkpoint',str(marker('save-repair')),
           *tap(270,450),'--settle']
    a,pf=run('save-recovery',fail,steps,checkpoints={marker('save-inject'):inject,marker('save-reading-failed'):reading,marker('save-quit-failed'):quit_failed,marker('save-home-failed'):failed('save-home-failed'),marker('save-retry-failed'):failed('save-retry-failed'),marker('save-stayed'):stayed,marker('save-reopened'):reopened,marker('save-repair'):repair})
    assert a['screen']=='Home'
    a,_=run('save-restart',fail,opening())
    assert a['presented']['position']==observed['save-home-failed']['presented']['position']
    REPORT['assertions']['authoritative_failure_retains_destination_retry_idempotent_stay_restart']=True
if CORRECTION:
    REPORT['native_base']='73c730656eefef1c5900aa4dc871221f2679be6e'
    REPORT['specs_base']='5e660f4f361811afba1bba03dd3c38d2c87fd061'
    REPORT['assertions']['not_saved_reopens_recovery_with_presented_context']=True
    for fixture,digest in REPORT['fixtures'].items():assert sha(sim.FIXTURES/fixture)==digest
    save()
    sys.exit(0)
# Fixed open failures use full surface and return to the launch origin; no password entry.
errors=[]
for fixture in ['locked.pdf','truncated.pdf']:
    d=fresh(fixture.replace('.','-'),PDF)
    a,p=run(fixture+'-failure',d,opening(PDF,fixture),PDF)
    assert a['error'] and a['presented'] is None
    errors.append((fixture,p))
    a,_=run(fixture+'-back',d,[*opening(PDF,fixture),*tap(292,450),'--settle'],PDF)
    assert a['screen'] in ['Home','Library']
REPORT['assertions']['full_open_failures_go_back_no_password_entry']=True
# Read-only source proof is checked again at the completed checkpoint.
for fixture,digest in REPORT['fixtures'].items():assert sha(sim.FIXTURES/fixture)==digest
save()

review()
