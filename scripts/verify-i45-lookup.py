#!/usr/bin/env python3
"""I4.5 production receipts. Actual StarDict/EPUB files, isolated state and the
shared simulator harness; online responses are deterministic loopback provider
boundaries, never evidence of real Wikipedia/Google/DeepL connectivity.
Build first. No user state, device, deployment or packaging is accessed.
"""
import hashlib, json, os, shutil
from pathlib import Path
import sim
from PIL import Image

OUT=Path(os.environ.get('VERSO_I45_OUT',str(sim.work_dir() / 'verso-i45')))
OUT.mkdir(parents=True,exist_ok=True)
BOOKS=OUT/'fixtures';BOOKS.mkdir(exist_ok=True)
BOOK=sim.epub(BOOKS/'lookup.epub','Lookup review',body='<p>leviathan, a creature of the deep, moved beyond the harbour. A whale followed the ship across the sea.</p>')
RIGHT=sim.epub(BOOKS/'right.epub','Lookup placement',body='<p style="text-align:right">leviathan</p>')
LOW=sim.epub(BOOKS/'lower.epub','Lookup lower selection',body='<p>leviathan</p>'*45)
D= ['Webster’s Unabridged','The Century Dictionary','WordNet']
DEFINITION='<tr>/lɪˈvaɪ.ə.θən/</tr> <i>1. n.</i> An immense sea animal, such as a <kref>whale</kref>.<ex>the barnacled hulls of the leviathan</ex><def><i>2. Scripture</i> A creature of the deep. In the Book of Job, it is beyond human power to catch or tame.</def><def><i>3. Figurative</i> Something of enormous size or power, such as a ship or institution.</def><def><i>Etymology</i> From Hebrew liwyāṯān, the name of a great creature of the deep.</def><def>In accounts of whaling, leviathan can mean a whale or evoke the immensity of the sea.</def><def>Usually lowercase as a common noun. Capitalized in names and titles such as Hobbes’s Leviathan.</def>'
WH='<tr>/weɪl/</tr> <i>n.</i> A large marine <b>mammal</b> with flippers and a horizontal tail.'
requests=[];failures={}
article='Leviathan is a creature of the sea described in ancient writing. The name is also used for something of enormous size or power.\n\nIn the Book of Job, Leviathan is beyond human power to catch or tame. Later writers use the name for whales and other great creatures.\n\n== Literary use ==\nThe word appears in accounts of whaling and in the title of a political book by Thomas Hobbes.'
def wiki(_,p):
    requests.append('wikipedia')
    if 'srsearch' in p:
        q=p['srsearch']
        if q=='busy' and failures.get(q,0)==0:
            failures[q]=1;return None
        names=['Leviathan','Leviathan (Hobbes book)','Leviathan (novel)','Leviathan (film)','Leviathan (ship)','Leviathan (album)']
        return {'query':{'search': [{'title':t,'snippet':'A concise article excerpt about '+t} for t in names]}}
    title=p['titles']
    returned_title='Leviathan — provider title' if title=='Leviathan (Hobbes book)' else title
    return {'query':{'pages':[{'title':returned_title,'extract':article,'canonicalurl':'https://en.wikipedia.org/wiki/Leviathan'}]}}
def translate(_,p):
    requests.append('google')
    value='Leviathan' if len(p['q'])<60 else 'Ein gewaltiges Geschöpf des Meeres bewegt sich jenseits des Hafens. Ein Wal folgt dem Schiff über das offene Meer.\nDer Name Leviathan bezeichnet in alten Erzählungen ein mächtiges Wesen, das sich der Kontrolle des Menschen entzieht. Später wurde das Wort auch für Wale und andere gewaltige Lebewesen verwendet.\nIn Berichten über die Seefahrt erinnert die Bezeichnung an die Größe des Ozeans und an die begrenzte Macht der Menschen. Die Seeleute betrachten das Wesen aus sicherer Entfernung.'
    return [[[value,p['q']]],None,'en']
WIKI=sim._serve(wiki)+'/{lang}';TRANSLATE=sim._serve(translate)+'/translate'
(OUT/'runtime').mkdir(exist_ok=True);shutil.copy2(sim.VERSO,OUT/'runtime/verso');sim.VERSO=OUT/'runtime/verso'
report={'checkpoint':'I4.5 combined refinement; fresh final-binary receipts, superseding prior 28-case evidence','binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'online_evidence':'Deterministic loopback provider boundary only; real online acceptance deferred to I4.9.','cases':[]}
def fixture(name,wide=False,expanded=True,fixed=False,dictionaries=True,**extra):
    data=sim.state(OUT/'state'/name,BOOKS,{'orientation':'landscape' if wide else 'portrait','dictionary_at_bottom':fixed,'dictionary_expanded':expanded,'translate_language':'de','koreader_progress':False,**extra})
    if dictionaries:
        for i,name_ in enumerate(D):
            entries=[('leviathan',DEFINITION if i==0 else ('<i>n.</i> A great creature of the deep, often identified with a <b>whale</b>.' if i==1 else 'The largest or most massive thing of its kind.')),('long','<def>A long original definition remains readable across measured pages.</def>'*160),('mammal','A warm-blooded vertebrate whose young are nourished with milk.'),('whale',WH)]
            if i==2:entries=[entry for entry in entries if entry[0]!='whale']
            sim.dictionary(data,name_,entries)
        prefs=[{'id':n+'/test.ifo','disabled':False} for n in D]
        (data/'dictionaries.json').write_text(json.dumps({'sets':[{'id':'default','name':'English reading','languages':[],'dictionaries':prefs},{'id':'quick','name':'Quick reference','languages':[],'dictionaries':prefs[2:]}]}))
    return data

def run(name,steps,wide=False,expanded=True,fixed=False,dictionaries=True,book=BOOK,device='pw5',**extra):
    data=fixture(name,wide,expanded,fixed,dictionaries,**extra)
    png=OUT/(name+'.png');before=len(requests)
    sim.run(png,['--book',str(book),'--settle',*steps,'--settle'],data,BOOKS,device=device,log=OUT/(name+'.log'),env={'XDG_DATA_HOME':str(data/'xdg'),'TMPDIR':str(sim.TEMP_DIR),'VERSO_CACHE':str(data/'cache'),'VERSO_SIM_LIGHT':'none','VERSO_WIKIPEDIA_URL':WIKI,'VERSO_TRANSLATE_URL':TRANSLATE})
    st=json.loads(png.with_suffix('.state.json').read_text())
    report['cases'].append({'name':name,'state':st,'provider_requests':requests[before:]})
    (OUT/'production.json').write_text(json.dumps(report,indent=2)+'\n')
    print(name,st['overlay'],flush=True);return st

def tap(r):x,y,w,h=r;return ['--tap',f'{x+w//2},{y+h//2}','--settle']
def edit(r,value):return [*tap(r),'--edit','clear','--text',value,'--edit','submit','--settle']
OPEN=['--long-press','120,55','--settle']
root=run('dictionary-portrait',OPEN);l=root['lookup'];assert l['matches']==3 and l['original'] and l['page']==0
assert not report['cases'][-1]['provider_requests'];anchor=root['presented'];selected=root['selection']['range']
land=run('dictionary-landscape',OPEN,wide=True);assert land['lookup']['rect'][2]==round(336*1236/360)
left=run('adaptive-left',['--long-press','1500,55','--settle'],wide=True,book=RIGHT);assert left['lookup']['rect'][0]==0
fixed=run('fixed-right',['--long-press','1500,55','--settle'],wide=True,fixed=True,book=RIGHT);assert fixed['lookup']['rect'][0]>0
low=['--long-press','120,1450','--settle']
top=run('adaptive-top',low,book=LOW);assert top['lookup']['rect'][1]==0
bottom=run('fixed-bottom',low,book=LOW,fixed=True);assert bottom['lookup']['rect'][1]>0
compact=run('compact',OPEN,expanded=False);assert compact['lookup']['rect'][3]==round(266*1236/360)
changed=run('dictionary-switch',[*OPEN,*tap(l['next_match'])]);assert changed['lookup']['dictionary'].startswith(D[1]) and changed['presented']==anchor
missing=run('missing',OPEN,dictionaries=False);assert missing['lookup']['matches']==0 and missing['lookup']['dictionary_state']=='missing'
miss=run('no-result',[*OPEN,*edit(l['heading'],'nothing')]);assert miss['lookup']['dictionary_state']=='no_result' and miss['lookup']['matches']==0 and miss['lookup']['depth']==1 and miss['selection']['range']==selected
picker_steps=[*OPEN,*tap(l['dictionary_picker'])]
p=run('dictionary-picker',picker_steps);assert p['lookup']['picker']['rows'][0]['selected']
# Whole name target, picker outside return, and committed nested query share the same owner.
returned=run('picker-return',[*picker_steps,'--tap','10,10']);assert returned['lookup']['picker'] is None and returned['selection']['range']==selected
nested_steps=[*OPEN,*edit(l['heading'],'whale')]
nested=run('nested',nested_steps);assert nested['lookup']['depth']==1 and not nested['lookup']['original'] and nested['selection']['range']==selected
editor=run('query-editor',[*nested_steps,*tap(nested['lookup']['heading']),'--edit','clear','--text','draft\nwith two lines']);assert editor['lookup']['keyboard'] and editor['lookup']['query']=='whale'
back=run('nested-back',[*nested_steps,'--tap','10,10']);assert back['lookup']['depth']==0 and back['lookup']['original'] and back['selection']['range']==selected
long_steps=[*OPEN,*edit(l['heading'],'long')]
long=run('definition-long',long_steps);assert long['lookup']['pages']>=4
body=long['lookup']['body'];x,y,w,h=body
paged=run('body-swipe',[*long_steps,'--swipe',f'{x+w//2},{y+h//2},{x+w//2},20']);assert paged['lookup']['page']==1 and paged['presented']==anchor and paged['selection']['range']==selected
expanded=run('expanded-pagination',[*long_steps,*tap(long['lookup']['pagination']['counter'])]);assert expanded['lookup']['pagination']['expanded'] and expanded['lookup']['pagination']['fit_error'] is None
number=run('pagination-keyboard',[*long_steps,*tap(long['lookup']['pagination']['counter']),*tap(expanded['lookup']['pagination']['field']),'--edit','clear','--text','2','--edit','submit']);assert number['lookup']['page']==1 and number['lookup']['query']=='long'
wiki_steps=[*OPEN,*tap(l['modes'][1])]
w=run('wikipedia-article',[*OPEN,*tap(land['lookup']['modes'][1])],wide=True);assert w['lookup']['tab']==1 and w['lookup']['article_open'] is not None and not w['lookup']['online_error'] and report['cases'][-1]['provider_requests']
wp=run('wikipedia-portrait',wiki_steps);matches=run('wikipedia-matches',[*wiki_steps,*tap(wp['lookup']['other_matches'])]);assert matches['lookup']['tab']==1 and matches['lookup']['chooser'] is None and matches['lookup']['wikipedia_matches']==6 and matches['lookup']['article_open'] is None
failures.clear();error_steps=[*wiki_steps,*edit(wp['lookup']['heading'],'busy')]
e=run('wikipedia-recovery',error_steps);assert e['lookup']['tab']==1 and e['lookup']['online_error']
# This query has no exact title: recovery correctly returns the six real hits.
failures.clear();retry=run('wikipedia-retry',[*error_steps,*tap(e['lookup']['retry'])]);assert retry['lookup']['tab']==1 and not retry['lookup']['online_error'] and retry['lookup']['wikipedia_matches']==6
tr=run('translation-short',[*OPEN,*tap(l['modes'][2])]);assert tr['lookup']['tab']==2 and tr['lookup']['answered_provider']=='Google' and report['cases'][-1]['provider_requests']==['google']
passage=['--hold-drag','90,55,1000,155','--settle']
bar=run('translation-selection',passage,wide=True);actions={a['label']:a['rect'] for a in bar['passage_actions']['actions']}
translated=run('translation-long',[*passage,*tap(actions['Translate'])],wide=True);assert translated['lookup']['pages']>1 and translated['selection']['range']==bar['selection']['range']
# Actual motion/rebuild owner; the original range survives rather than a screen coordinate.
rot=run('orientation-change',[*OPEN,'--turn','landscape','--settle'],device='oasis3',auto_rotate='all');assert rot['viewport'][0]>rot['viewport'][1] and rot['lookup']['original'] and rot['selection']['range']==selected
# Combined-refinement scenarios are fresh production paths, not prior receipts.
# Original lookup -> word tap -> edited query -> Back, with the same Reader range.
def stable_disabled(state, original, reference):
    lookup=state['lookup']
    assert lookup['selection_actions_enabled']==[original]*4
    assert all(r[2]>0 and r[3]>0 for r in lookup['actions'])
    assert lookup['actions']==reference['lookup']['actions']
    assert state['selection']['range']==reference['selection']['range']
    assert state['presented']==reference['presented']

for wide,reference in [(False,root),(True,land)]:
    suffix='landscape' if wide else 'portrait'
    rl=reference['lookup']
    stable_disabled(reference,True,reference)
    edited_steps=[*OPEN,*edit(rl['heading'],'whale')]
    edited=run('edited-'+suffix,edited_steps,wide=wide)
    stable_disabled(edited,False,reference)
    blocked=run('disabled-actions-'+suffix,[*edited_steps,*[step for r in edited['lookup']['actions'] for step in tap(r)]],wide=wide)
    stable_disabled(blocked,False,reference)
    assert blocked['lookup']['query']=='whale' and blocked['lookup']['depth']==1
    spelling=run('same-spelling-'+suffix,[*edited_steps,*edit(edited['lookup']['heading'],'leviathan')],wide=wide)
    stable_disabled(spelling,False,reference)
    restored=run('original-return-'+suffix,[*edited_steps,*tap(edited['lookup']['history'])],wide=wide)
    stable_disabled(restored,True,reference)

# A real definition-word tap uses the native styled-text hit owner.
word_steps=[*OPEN,'--tap','945,685','--settle']
word=run('definition-word',word_steps)
assert word['lookup']['query']=='whale' and word['lookup']['depth']==1
stable_disabled(word,False,root)
rot_nested=run('nested-orientation',[*nested_steps,'--turn','landscape','--settle'],device='oasis3',auto_rotate='all')
assert not rot_nested['lookup']['original'] and rot_nested['lookup']['selection_actions_enabled']==[False]*4
assert rot_nested['selection']['range']==selected

picker_land=run('dictionary-picker-landscape',[*OPEN,*tap(land['lookup']['dictionary_picker'])],wide=True)
picker_status=run('dictionary-picker-status',[*nested_steps,*tap(nested['lookup']['dictionary_picker'])])
rows=picker_status['lookup']['picker']['rows']
assert any(r['status'] is not None and not r['enabled'] for r in rows)
for case in [p,picker_land]:
    rows=case['lookup']['picker']['rows']
    assert len(rows)==3 and all(r['status'] is None for r in rows)
    scale=case['viewport'][1]/360 if case['viewport'][0]>case['viewport'][1] else case['viewport'][0]/360
    assert all(abs(r['rect'][3]/scale-44)<0.6 for r in rows)

# Provider-returned article title differs from both the query and search-hit title.
match_body=matches['lookup']['body'];mx,my,mw,mh=match_body
article_changed=run('wikipedia-provider-title',[*wiki_steps,*tap(wp['lookup']['other_matches']),'--tap',f'{mx+mw//2},{my+round(72*1236/360)}','--settle'])
assert article_changed['lookup']['article_title']=='Leviathan — provider title'
assert article_changed['lookup']['query']=='leviathan' and article_changed['selection']['range']==selected
assert article_changed['lookup']['depth']==0
wiki_land_steps=[*OPEN,*tap(land['lookup']['modes'][1])]
wiki_land_list=run('wikipedia-matches-landscape',[*wiki_land_steps,*tap(w['lookup']['other_matches'])],wide=True)
assert wiki_land_list['lookup']['wikipedia_matches']==6
tr_land=run('translation-short-landscape',[*OPEN,*tap(land['lookup']['modes'][2])],wide=True)
for translated_case in [tr,tr_land,translated]:
    assert translated_case['lookup']['from_code']=='Auto · EN'
    assert translated_case['lookup']['to_code']=='DE'
    assert translated_case['lookup']['answered_provider']=='Google'
fallback=run('translation-fallback',[*OPEN,*tap(l['modes'][2])],translate_provider='deepl')
assert fallback['lookup']['answered_provider']=='Google'

# Parsed on-disk XDXF has distinct example and definition blocks and link semantics.
blocks=root['lookup']['definition_blocks']
assert not any('whale.the' in b['text'] for b in blocks)
example=next(b for b in blocks if b['text']=='the barnacled hulls of the leviathan')
assert all(span['italic'] for span in example['spans'])
assert any(span['link'] for b in blocks for span in b['spans'])
# Full-width boundary pixels independently verify drawing, not just allocations.
measurements=[]
for case in report['cases']:
    lookup=case['state'].get('lookup')
    if not lookup or lookup['keyboard'] or lookup['picker'] or lookup['chooser']:continue
    x,y,width,height=lookup['rect']
    screen=case['state']['viewport'];scale=(screen[1] if screen[0]>screen[1] else screen[0])/360
    pane_right=x+width-(round(56*scale) if screen[0]>screen[1] else 0)
    image=Image.open(OUT/(case['name']+'.png')).convert('L')
    ys=[lookup['divider']]
    pager=lookup['pagination']['collapsed']
    if pager[2]>0:
        bar=lookup['pagination']['bar']
        ys.append(bar[1] if bar[2]>0 else pager[1])
    for line in ys:
        pixels=[image.getpixel((xx,line)) for xx in range(x+3,pane_right-3)]
        assert max(pixels)==min(pixels) and max(pixels)<230,(case['name'],line,min(pixels),max(pixels))
    measurements.append({'case':case['name'],'pane':[x,pane_right],'full_width_rules':ys})
# Child boundaries are drawn after selected-row fills as well.
for case in report['cases']:
    lookup=case['state'].get('lookup')
    if not lookup or not (lookup['picker'] or lookup['chooser']):continue
    child=lookup['picker'] or lookup['chooser']
    x,y,width,height=lookup['rect']
    ys=[child['body'][1]]
    scale=(case['state']['viewport'][1] if case['state']['viewport'][0]>case['state']['viewport'][1] else case['state']['viewport'][0])/360
    if lookup['picker']:ys.append(y+round(44*scale))
    pager=child['pagination']['collapsed']
    if pager[2]>0:ys.append(pager[1])
    image=Image.open(OUT/(case['name']+'.png')).convert('L')
    for line in ys:
        pixels=[image.getpixel((xx,line)) for xx in range(x+3,x+width-3)]
        assert max(pixels)==min(pixels) and max(pixels)<230,(case['name'],line,min(pixels),max(pixels))
    measurements.append({'case':case['name'],'pane':[x,x+width],'full_width_child_rules':ys})
report['boundary_measurements']=measurements
assert all(not c['provider_requests'] for c in report['cases'] if c['name'] in ['dictionary-portrait','dictionary-landscape','compact','dictionary-switch','nested','body-swipe'])
report['passed']=True;(OUT/'production.json').write_text(json.dumps(report,indent=2)+'\n');print('PASS',len(report['cases']),report['binary_sha256'])
