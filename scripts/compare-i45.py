#!/usr/bin/env python3
"""Assemble exactly four I4.5 review sheets from actual production captures
and owner-amended canonical frames. No scene or provider response is generated here.
"""
import json, os
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
import sim
N=Path(os.environ.get('VERSO_I45_OUT','/private/tmp/verso-i45'))
C=Path(os.environ.get('VERSO_I45_CANONICAL','/private/tmp/verso-i45-canonical'))
DEST=Path(os.environ.get('VERSO_I45_COMPARISONS',str(sim.ROOT.parent/'Verso Reader Redesign/artifacts/i4.5')))
DEST.mkdir(parents=True,exist_ok=True)
report=json.loads((N/'production.json').read_text());assert report['passed']
font=ImageFont.truetype(str(sim.ROOT/'assets/fonts/Inter-Regular.ttf'),14)
small=ImageFont.truetype(str(sim.ROOT/'assets/fonts/Inter-Regular.ttf'),11)
plans={
 'A-dictionary':('Dictionary · compact / expanded header',[('53A','compact','Compact portrait; full-width rules'),('53B','dictionary-portrait','Expanded portrait'),('53C','dictionary-landscape','Landscape')]),
 'B-nested':('Nested lookup · history, editor and shared picker',[('53D','definition-word','Native definition-word lookup; stable disabled actions'),('query-editor','query-editor','Query editor; unsubmitted draft'),('56A','dictionary-picker','Whole-name picker; actual installed dictionaries')]),
 'C-wikipedia':('Wikipedia · article and returned matches',[('54B','wikipedia-article','Article; existing native heading / paragraph support'),('54A','wikipedia-matches','Other matches; actual returned hit count')]),
 'D-translation':('Translation · languages, actual provider and measured pages',[('55A','translation-short','Short result; no duplicate source block'),('55B','translation-long','Long result; actual native pagination')]),
}
for filename,(title,pairs) in plans.items():
    rows=[]
    for ref,native,label in pairs:
        a=Image.open(C/(ref+'.png')).convert('RGB');b=Image.open(N/(native+'.png')).convert('RGB')
        shape=(480,360) if a.width>a.height else (360,480)
        # Native composition is uniformly normalized, never cropped into a fake state.
        b=b.resize(shape,Image.Resampling.LANCZOS)
        row=Image.new('RGB',(1024,shape[1]+56),'white');d=ImageDraw.Draw(row)
        d.text((16,8),label,font=font,fill='black')
        d.text((16,30),'Amended canonical '+ref,font=small,fill='#555555')
        d.text((528,30),'Production native · authored fixture data',font=small,fill='#555555')
        row.paste(a,(16,52));row.paste(b,(528,52));rows.append(row)
    sheet=Image.new('RGB',(1056,96+sum(r.height+16 for r in rows)),'#eeeeee');d=ImageDraw.Draw(sheet)
    d.text((16,12),'I4.5 · '+title,font=font,fill='black')
    d.text((16,36),'Combined refinement · owner review pending · 166 canonical IDs · actual source semantics',font=small,fill='#444444')
    d.text((16,54),'Online panels: deterministic loopback provider boundary, not successful real online requests.',font=small,fill='#444444')
    d.text((16,72),'Native SHA-256: '+report['binary_sha256'],font=small,fill='#444444')
    y=96
    for row in rows:sheet.paste(row,(16,y));y+=row.height+16
    sheet.save(DEST/(filename+'.png'))
(DEST/'evidence.json').write_text(json.dumps({'native_sha256':report['binary_sha256'],'production_cases':len(report['cases']),'online_boundary':report['online_evidence'],'canonical_count':166,'sheets':list(plans)},indent=2)+'\n')
print('Wrote exactly four comparison sheets to',DEST)
