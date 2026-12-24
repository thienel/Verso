#!/usr/bin/env python3
"""I4.3 production Reader checks; disposable document copies and real UI routes.

Build the desktop binary first. Receipts and transient captures go to the verification directory;
only three native comparison sheets are retained for review. No real user data.
"""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from zipfile import ZipFile
import sim
from PIL import Image, ImageDraw

OUT = Path(os.environ.get('VERSO_I43_OUT', str(sim.work_dir() / 'verso-i43-verification')))
OUT.mkdir(parents=True, exist_ok=True)
runtime=OUT/'runtime'
runtime.mkdir(exist_ok=True)
shutil.copy2(sim.VERSO,runtime/'verso')
sim.VERSO=runtime/'verso'
BOOKS = OUT/'fixtures'
BOOKS.mkdir(exist_ok=True)
sha = lambda p: hashlib.sha256(Path(p).read_bytes()).hexdigest()
REPORT = {'native_base': subprocess.check_output(['git','rev-parse','HEAD'],cwd=sim.ROOT,text=True).strip(),
          'design_base':'5e660f4','binary_sha256':sha(sim.VERSO),'fixtures':{},'cases':[]}
for name in ['reader.epub','search.epub','footnotes.epub','text.pdf','image.pdf','outline.pdf','comic.cbz']:
    source=sim.FIXTURES/name
    if source.exists():
        shutil.copy2(source,BOOKS/name)
        REPORT['fixtures'][name]=sha(source)

# Real, nested and long outline entries; every target exists in the EPUB.
body='';toc=[]
for part in range(1,9):
    anchor=f'p{part}'
    toc.append((1,f'Part {part} · The harbour years',anchor))
    body+=f'<h1 id="{anchor}">Part {part}</h1><p>At the harbour, the keeper watched the tide.</p>'
    for chapter in range(1,5):
        anchor=f'p{part}c{chapter}'
        label=f'{part}.{chapter} · The keeper’s account of the crossing and the distant lights beyond the harbour'
        toc.append((2,label,anchor));body+=f'<h2 id="{anchor}">{label}</h2><p>'+'The sea was quiet. '*50+'</p>'
sim.epub(BOOKS/'outline.epub','Harbour outline',body=body,toc=toc)
sim.epub(BOOKS/'plain.epub','Plain text',body='<p>This publication supplies no outline or headings.</p>')
# A long resolved footnote, with nested content retained as text, not an interactive lookup stack.
with ZipFile(BOOKS/'footnotes.epub') as src, ZipFile(BOOKS/'long-notes.epub','w') as dst:
    for item in src.infolist():
        data=src.read(item.filename)
        if item.filename=='star.xhtml':
            data=data.replace(b'Fourth note, a file of its own.',b'Fourth note, a file of its own.'+b'<p>A long note with <i>styled</i> context and <a href="text.xhtml#two">a nested reference</a>.</p>'*100)
        dst.writestr(item,data)
for name in ['outline.epub','plain.epub','long-notes.epub']:
    REPORT['fixtures'][name]=sha(BOOKS/name)

SCALE=1236/360

def tap(x,y): return ['--tap',f'{round(x*SCALE)},{round(y*SCALE)}']
def center(rect): x,y,w,h=rect;return ['--tap',f'{x+w//2},{y+h//2}']
# Accepted I4.8.A invocation: Reader Menu uses the bottom-center zone.
def menu(wide=False):return tap(240 if wide else 180,350 if wide else 470)
def action(index,wide=False):
    s=sim.Screen(1648 if wide else 1236,1236 if wide else 1648,300)
    return s.menu_button(index)
def opening(name):return ['--book',str(BOOKS/name),'--settle']
def run(name,book,steps=(),wide=False,settings=None):
    assert sha(sim.VERSO)==REPORT['binary_sha256'], 'Binary changed during verification'
    data=sim.state(OUT/'state'/name,BOOKS,{'orientation':'landscape' if wide else 'portrait','koreader_progress':False,**(settings or {})})
    png=OUT/(name+'.png')
    sim.run(png,[*opening(book),*steps,'--settle'],data,BOOKS,device='pw5',log=OUT/(name+'.log'),env={'XDG_DATA_HOME':str(data/'xdg'),'TMPDIR':str(sim.TEMP_DIR),'VERSO_CACHE':str(data/'cache'),'VERSO_SIM_LIGHT':'none'})
    assert sha(sim.VERSO)==REPORT['binary_sha256'], 'Binary changed during verification'
    state=json.loads(png.with_suffix('.state.json').read_text())
    assert state['screen']=='Reader' and (state['ready'] or ('--pagination-swipe' in sys.argv and state['overlay'] in ['text','layout'] and state['presented'])) and state['error'] is None,(name,state)
    REPORT['cases'].append({'name':name,'book':book,'wide':wide,'steps':steps,'state':state,'png_sha256':sha(png)})
    (OUT/'verification.json').write_text(json.dumps(REPORT,indent=2)+'\n')
    print(name,'captured',flush=True)
    return state,png

# Nonvisual pagination checks reuse real Reader routes and disposable state.
if '--pagination-swipe' in sys.argv:
    REPORT['design_base']='41a7e68'
    def swipe(x,y,dx,dy):
        return ['--swipe',','.join(str(round(v*SCALE)) for v in (x,y,x+dx,y+dy))]
    contents=[*menu(),*action(0)]
    first,_=run('swipe-contents-base','outline.epub',contents)
    for mode in ['horizontal','vertical','both']:
        moved,_=run('swipe-contents-'+mode,'outline.epub',[*contents,*swipe(180,180,0,-100)],settings={'pagination_swipe':mode})
        assert moved['presented']==first['presented']
        assert moved['contents']['page']==(first['contents']['page'] if mode=='horizontal' else first['contents']['page']+1),moved['contents']
    search=[*menu(),*action(4),'--text','ada','--edit','submit']
    results,_=run('swipe-search-base','search.epub',search)
    moved,_=run('swipe-search-next','search.epub',[*search,*swipe(180,180,0,-100)])
    assert moved['search']['list_page']==1 and moved['presented']==results['presented']
    keyboard,_=run('swipe-search-keyboard','search.epub',[*menu(),*action(4),*swipe(180,180,0,-100)])
    assert keyboard['search']['keyboard'] and keyboard['search']['list_page']==0
    # One real marker resolves a long whole-file footnote.
    with ZipFile(BOOKS/'long-notes.epub') as src, ZipFile(BOOKS/'swipe-note.epub','w') as dst:
        for item in src.infolist():
            data=src.read(item.filename)
            if item.filename=='text.xhtml':
                data=b'<html xmlns="http://www.w3.org/1999/xhtml"><body><p>Marker<a href="star.xhtml">*</a></p></body></html>'
            dst.writestr(item,data)
    origin,_=run('swipe-note-origin','swipe-note.epub')
    note_steps=center(origin['links'][0]['rect'])
    note,_=run('swipe-note-base','swipe-note.epub',note_steps)
    x,y,w,h=note['footnote']['rect']
    bx,by=(x+w/2)/SCALE,(y+h/2)/SCALE
    moved,_=run('swipe-note-next','swipe-note.epub',[*note_steps,*swipe(bx,by,0,-80)])
    assert moved['footnote']['page']==1 and moved['presented']==note['presented']
    outside,_=run('swipe-note-outside','swipe-note.epub',[*note_steps,*swipe(180,80,-100,0)])
    assert outside['footnote']['page']==0 and outside['presented']==note['presented']
    fonts=[*menu(),*action(2),*tap(90,235)]
    font,_=run('swipe-font-base','reader.epub',fonts)
    assert font['font_pagination']['picker'],font
    x,y,w,h=font['font_pagination']['body']
    font_after,_=run('swipe-font-previous','reader.epub',[*fonts,*swipe((x+w/2)/SCALE,(y+h/2)/SCALE,0,100)])
    assert font_after['font_pagination']['page']==max(1,font['font_pagination']['page']-1)
    assert font_after['typography']==font['typography'] and font_after['presented']==font['presented']
    bars=[*menu(),*action(3),*tap(205,88),*tap(60,365),*tap(260,448)]
    bar,_=run('swipe-bars-base','reader.epub',bars)
    assert bar['draft']['picker']==1,bar
    bar_after,_=run('swipe-bars-next','reader.epub',[*bars,*swipe(180,330,0,-70)])
    assert bar_after['draft']['picker']==2 and bar_after['presented']==bar['presented']
    for case in REPORT['cases']:
        records=list((OUT/'state'/case['name']/'books').glob('*.json'))
        assert len(records)==1,(case['name'],records)
        saved=json.loads(records[0].read_text())
        assert saved['position']==case['state']['presented']['position'],case['name']
    REPORT['saved_position_checks']=len(REPORT['cases'])
    REPORT['verified']='All five adopted production surfaces; modes, modal input, outside note isolation and unchanged Reader presentation.'
    (OUT/'verification.json').write_text(json.dumps(REPORT,indent=2)+'\n')
    print('Pagination swipe production checks passed',flush=True)
    sys.exit(0)

chosen={'contents':[],'search':[],'footnote':[]}
if '--fidelity' in sys.argv:
    # Focused additions exercise corrections through the same Reader and worker.
    sim.epub(BOOKS/'capped.epub','Capped search',body=''.join(f'<p>Paragraph {i}. Limitword on the shore.</p>' for i in range(620)))
    REPORT['fixtures']['capped.epub']=sha(BOOKS/'capped.epub')
    for wide in [False,True]:
        suffix='landscape' if wide else 'portrait';height=360 if wide else 480
        contents=[*menu(wide),*action(0,wide)]
        state,png=run('contents-'+suffix,'outline.epub',contents,wide)
        chosen['contents'].append((png,'Native · '+suffix))
        parent=state['contents']['visible'][0];x,y,w,h=parent['rect']
        jumped,_=run('contents-group-jump-'+suffix,'outline.epub',[*contents,'--tap',f'{x+w-30},{y+h//2}'],wide)
        assert jumped['overlay']=='none'
        folded,_=run('contents-fold-'+suffix,'outline.epub',[*contents,*center(parent['rect'])],wide)
        assert folded['presented']==state['presented']
        search=[*menu(wide),*action(4,wide)]
        result_steps=[*search,'--text','ada','--edit','submit']
        result,_=run('search-results-'+suffix,'search.epub',result_steps,wide)
        assert result['search']['hits']==200 and '200 results' in result['search']['summary']
        hit=result['search']['results'][-1]
        visit=[*result_steps,*center(hit['rect'])]
        opened,_=run('search-open-'+suffix,'search.epub',visit,wide)
        assert opened['search']['current']==hit['index'] and opened['search']['marks']>0
        unfold=tap(330 if not wide else 450,height-6) if opened['search']['folded'] else []
        reopened,png=run('search-selected-return-'+suffix,'search.epub',[*visit,*unfold,*tap(160,height-26)],wide)
        assert reopened['overlay']=='search' and reopened['search']['current']==hit['index']
        assert any(r['selected'] and r['index']==hit['index'] for r in reopened['search']['results'])
        chosen['search'].append((png,'Selected result · '+suffix))
        cleared,_=run('search-clear-'+suffix,'search.epub',[*result_steps,*center(result['search']['clear'])],wide)
        assert cleared['search']['draft']=='' and cleared['search']['query']=='ada' and cleared['search']['hits']==200 and cleared['search']['keyboard']
        cap_steps=[*search,'--text','limitword','--edit','submit']
        capped,_=run('search-capped-'+suffix,'capped.epub',cap_steps,wide)
        assert capped['search']['hits']==500 and '500+' in capped['search']['summary'] and 'Limited' in capped['search']['status']
        first=capped['search']['results'][0]
        cap_hit,_=run('search-capped-hit-'+suffix,'capped.epub',[*cap_steps,*center(first['rect'])],wide)
        assert '500+' in cap_hit['search']['counter']
        origin,_=run('note-origin-'+suffix,'footnotes.epub',wide=wide)
        marker=origin['links'][1]['rect']
        short,png=run('footnote-short-'+suffix,'footnotes.epub',center(marker),wide)
        assert short['overlay']=='footnote' and short['presented']==origin['presented']
        chosen['footnote'].append((png,'Short note · '+suffix))
        for lower in [False,True]:
            label='lower' if lower else 'upper';fixture='marker-'+suffix+'-'+label+'.epub'
            count=(14 if not wide else 10) if lower else 1
            with ZipFile(BOOKS/'long-notes.epub') as src, ZipFile(BOOKS/fixture,'w') as dst:
                for item in src.infolist():
                    data=src.read(item.filename)
                    if item.filename=='text.xhtml':
                        body='<p>Before the note.</p>'*count+'<p>A starred marker<a id="m4" href="star.xhtml">*</a> points at a whole file.</p>'
                        data=('<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Marker placement</title></head><body>'+body+'</body></html>').encode()
                    dst.writestr(item,data)
            REPORT['fixtures'][fixture]=sha(BOOKS/fixture)
            base,_=run('marker-'+suffix+'-'+label,fixture,wide=wide)
            mark=next(link for link in base['links'] if link['note']) if any('note' in link for link in base['links']) else base['links'][0]
            note,png=run('footnote-'+label+'-'+suffix,fixture,center(mark['rect']),wide)
            assert note['overlay']=='footnote' and note['presented']==base['presented']
            x,y,w,h=note['footnote']['rect'];mx,my,mw,mh=note['footnote']['marker']
            assert h<=note['viewport'][1]*.55+1 and (y+h<=my or y>=my+mh)
            assert (my>note['viewport'][1]*.5)==lower,(label,my,note['viewport'])
            assert (y==0)==lower,(label,y)
            if (not wide and not lower) or (wide and lower):chosen['footnote'].append((png,label.capitalize()+' marker · '+suffix))
            if lower:
                outside=tap(10,height-10)
                dismissed,_=run('footnote-dismiss-'+suffix,fixture,[*center(mark['rect']),*outside],wide)
                assert dismissed['overlay']=='none' and dismissed['presented']==base['presented']
                go,_=run('footnote-go-'+suffix,fixture,[*center(mark['rect']),*center(note['footnote']['go'])],wide)
                assert go['overlay']=='none' and go['presented']['position']!=base['presented']['position']
else:
    for wide in [False,True]:
        suffix='landscape' if wide else 'portrait';height=360 if wide else 480
        base,_=run('outline-origin-'+suffix,'outline.epub',wide=wide)
        contents=[*menu(wide),*action(0,wide)]
        state,png=run('contents-'+suffix,'outline.epub',contents,wide)
        assert state['overlay']=='contents' and state['presented']==base['presented']
        chosen['contents'].append((png,'Native · '+suffix))
        first=state['contents']['visible'][0]
        expanded,_=run('contents-fold-'+suffix,'outline.epub',[*contents,*center(first['rect'])],wide)
        assert expanded['presented']==base['presented'] and all(not row['title'].startswith('1.') for row in expanded['contents']['visible'])
        leaf=next(row for row in reversed(state['contents']['visible']) if row['title'].startswith('1.'))
        jumped,_=run('contents-jump-'+suffix,'outline.epub',[*contents,*center(leaf['rect'])],wide)
        assert jumped['overlay']=='none' and jumped['presented']['position']!=base['presented']['position']
        closed,_=run('contents-dismiss-'+suffix,'outline.epub',[*contents,*tap(336 if not wide else 456,22)],wide)
        assert closed['overlay']=='none' and closed['presented']==base['presented']

        search=[*menu(wide),*action(4,wide)]
        draft,_=run('search-draft-'+suffix,'search.epub',[*search,'--text','ada'],wide)
        assert draft['search']['keyboard'] and not draft['search']['query'] and draft['search']['hits']==0
        result_steps=[*search,'--text','ada','--edit','submit']
        result,png=run('search-results-'+suffix,'search.epub',result_steps,wide)
        assert result['search']['hits']==200 and not result['search']['keyboard']
        chosen['search'].append((png,'Native results · '+suffix))
        if not wide:
            counter=result['search']['pagination']['counter']
            expanded,_=run('search-expanded','search.epub',[*result_steps,*center(counter)])
            assert expanded['search']['pagination']['expanded']
            field=expanded['search']['pagination']['field']
            rotated,_=run('search-collection-draft-rotation','search.epub',[*result_steps,*center(counter),*center(field),'--edit','clear','--text','2','--turn','landscape'])
            assert rotated['search']['pagination']['expanded'] and rotated['search']['pagination']['editing'] and rotated['search']['pagination']['draft']=='2'
            assert rotated['presented']['position']==result['search']['origin']

        hit=result['search']['results'][-1]
        visit=[*result_steps,*center(hit['rect'])]
        opened,_=run('search-hit-'+suffix,'search.epub',visit,wide)
        assert opened['overlay']=='none' and opened['search']['current']==hit['index'] and opened['search']['marks']>0
        assert opened['presented']['page']==hit['page']
        # The session origin remains a document anchor across the production rotation rebuild.
        rotated,_=run('search-rotation-'+suffix,'search.epub',[*visit,'--turn','portrait' if wide else 'landscape'],wide)
        assert rotated['search']['origin']==opened['search']['origin'] and rotated['search']['current']==opened['search']['current']
        unfold=tap(330 if not wide else 450,height-6) if opened['search']['folded'] else []
        returned,_=run('search-return-'+suffix,'search.epub',[*visit,*unfold,*tap(25,height-26)],wide)
        assert returned['search']['origin'] is None and returned['search']['folded'] is None
        assert returned['presented']['position']==result['search']['origin']
        zero,_=run('search-zero-'+suffix,'search.epub',[*search,'--text','absent phrase','--edit','submit'],wide)
        assert zero['search']['hits']==0 and zero['search']['origin']==result['search']['origin']
        whitespace,_=run('search-whitespace-'+suffix,'search.epub',[*search,'--text','   ','--edit','submit'],wide)
        assert whitespace['search']['keyboard'] and whitespace['search']['hits']==0

        notes,_=run('note-origin-'+suffix,'footnotes.epub',wide=wide)
        links=notes['links'];assert len(links)>=3
        marker=links[1]['rect']
        note,png=run('footnote-short-'+suffix,'footnotes.epub',center(marker),wide)
        assert note['overlay']=='footnote' and note['presented']==notes['presented']
        chosen['footnote'].append((png,'Short note · '+suffix))
        x,y,w,h=note['footnote']['rect'];assert h<=note['viewport'][1]*.55+1
        outside=tap(10,height-10 if y==0 else 10)
        dismissed,_=run('footnote-dismiss-'+suffix,'footnotes.epub',[*center(marker),*outside],wide)
        assert dismissed['overlay']=='none' and dismissed['presented']==notes['presented']
        goto,_=run('footnote-go-'+suffix,'footnotes.epub',[*center(marker),*center(note['footnote']['go'])],wide)
        assert goto['overlay']=='none' and goto['presented']['position']!=notes['presented']['position']
        long_origin,_=run('long-note-origin-'+suffix,'long-notes.epub',wide=wide)
        star=next(link for link in long_origin['links'] if link['id']==4)
        long,png=run('footnote-long-'+suffix,'long-notes.epub',center(star['rect']),wide)
        assert long['overlay']=='footnote' and long['footnote']['pages']>1 and long['presented']==long_origin['presented']
        x,y,w,h=long['footnote']['rect'];mx,my,mw,mh=star['rect']
        assert y+h<=my or y>=my+mh
        chosen['footnote'].append((png,'Long note · '+suffix))

    # Fixed-format capability and actual text/outline adapters.
    for fixture in ['text.pdf','image.pdf','comic.cbz','plain.epub']:
        state,_=run('capability-'+fixture.replace('.','-'),fixture,menu())
        assert state['overlay']=='menu'
        if fixture in ['image.pdf','comic.cbz']:assert 'Search' not in state['actions']
        if fixture in ['comic.cbz','image.pdf']:assert 'Contents' not in state['actions']
        if fixture=='plain.epub':assert ('Contents' in state['actions'])==state['has_outline']
    for wide in [False,True]:
        suffix='landscape' if wide else 'portrait'
        pdf,png=run('pdf-contents-'+suffix,'text.pdf',[*menu(wide),*action(0,wide)],wide)
        assert pdf['overlay']=='contents' and pdf['contents']['visible']
        row=pdf['contents']['visible'][0];x,y,w,h=row['rect']
        target=['--tap',f'{x+w-40},{y+h//2}']
        opened,_=run('pdf-outline-jump-'+suffix,'text.pdf',[*menu(wide),*action(0,wide),*target],wide)
        assert opened['overlay']=='none' and opened['presented']['page']==1
        text,png_search=run('pdf-search-'+suffix,'text.pdf',[*menu(wide),*action(4,wide),'--text','page','--edit','submit'],wide)
        assert text['overlay']=='search' and text['search']['hits']>0
        hit=text['search']['results'][-1]
        shown,_=run('pdf-search-hit-'+suffix,'text.pdf',[*menu(wide),*action(4,wide),'--text','page','--edit','submit',*center(hit['rect'])],wide)
        assert shown['search']['current']==hit['index'] and shown['presented']['page']==hit['page'] and shown['search']['marks']>0
        if not wide:
            chosen['contents'].append((png,'Native PDF outline'))
            chosen['search'].append((png_search,'Native PDF text search'))

# Exactly three native sheets; canonical references are retained source captures.
DESIGN=sim.design_root() if os.environ.get('VERSO_DESIGN_ROOT') else None
references={'contents':['31A','32B'],'search':['35A','38A'],'footnote':['45A','45B']}
for feature,items in chosen.items():
    cards=[]
    for path,label in items:
        source=Image.open(path).convert('RGB');size=(360,480) if source.width<source.height else (480,360)
        source=source.resize(size,Image.Resampling.LANCZOS)
        card=Image.new('RGB',(500,520),'white');ImageDraw.Draw(card).text((10,8),label,fill='black');card.paste(source,(10,32));cards.append(card)
    # Use two existing canonical images when present; do not regenerate unrelated inventories.
    for frame in references[feature] if DESIGN else ():
        candidates=list((DESIGN/'artifacts/screenshots/batches').glob('*/'+frame+'.png'))
        if candidates:
            source=Image.open(candidates[0]).convert('RGB');source.thumbnail((480,480))
            card=Image.new('RGB',(500,520),'white');ImageDraw.Draw(card).text((10,8),'Frozen canonical '+frame+' · different document fixture',fill='black');card.paste(source,(10,32));cards.append(card)
    columns=2;rows=(len(cards)+1)//2
    sheet=Image.new('RGB',(1000,rows*520+40),'#eeeeee');ImageDraw.Draw(sheet).text((16,12),'I4.3 '+feature+' · local production evidence · owner acceptance pending',fill='black')
    for i,card in enumerate(cards):sheet.paste(card,((i%columns)*500,40+(i//columns)*520))
    sheet.save(OUT/(feature+'-comparison.png'))
REPORT['sheets']=[feature+'-comparison.png' for feature in chosen]
changed=subprocess.check_output(['git','diff','--name-only','3e90f874'],cwd=sim.ROOT,text=True).splitlines()
changed+=subprocess.check_output(['git','ls-files','--others','--exclude-standard'],cwd=sim.ROOT,text=True).splitlines()
REPORT['source_hashes']={name:sha(sim.ROOT/name) for name in changed if (sim.ROOT/name).is_file() and Path(name).suffix in ['.rs','.py','.svg']}
REPORT['verified']=True
(OUT/'verification.json').write_text(json.dumps(REPORT,indent=2)+'\n')
for path in OUT.glob('*.png'):
    if not path.stem.endswith('-comparison'):path.unlink()
print('Verified',len(REPORT['cases']),'production scenarios; three native comparison sheets.',flush=True)
