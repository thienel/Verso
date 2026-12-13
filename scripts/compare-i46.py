#!/usr/bin/env python3
"""Exactly three lean canonical/native review sheets from I4.6.B receipts."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
ROOT=Path(__file__).resolve().parents[1]
NATIVE=Path('/private/tmp/verso-i46-home')
DESIGN=Path('/private/tmp/verso-i46-design')
OUT=ROOT.parent/'Verso Reader Redesign/artifacts/i46b'
OUT.mkdir(parents=True,exist_ok=True)
try: FONT=ImageFont.truetype('/System/Library/Fonts/Supplemental/Arial.ttf',15)
except OSError: FONT=ImageFont.load_default()

def sheet(name,title,rows,notes,subtitle="Canonical reference (left) / production native binary (right)"):
    width=max(2*w+60 for _,_,_,w,_ in rows)
    height=70+sum(h+48 for _,_,_,_,h in rows)+len(notes)*23+20
    canvas=Image.new('RGB',(width,height),'#eeeeee'); draw=ImageDraw.Draw(canvas)
    draw.text((20,12),title,fill='black',font=FONT)
    draw.text((20,35),subtitle,fill='#444444',font=FONT)
    y=65
    for label,left,right,w,h in rows:
        draw.text((20,y),label,fill='black',font=FONT);y+=25
        x=(width-2*w-20)//2
        for source,xx in [(left,x),(right,x+w+20)]:
            image=Image.open(source).convert('RGB').resize((w,h),Image.Resampling.LANCZOS)
            canvas.paste(image,(xx,y))
            draw.rectangle((xx,y,xx+w-1,y+h-1),outline='#777777')
        y+=h+23
    for line in notes: draw.text((20,y),line,fill='#444444',font=FONT);y+=23
    path=OUT/name;canvas.save(path);print(path)

if __name__ == "__main__":
    sheet('A-home-carousel.png','A. Home carousel - representative later pages',[
     ('Portrait, page two',DESIGN/'57A-page2.png',NATIVE/'home-portrait-page2.png',360,480),
     ('Landscape, page two',DESIGN/'57B-page2.png',NATIVE/'home-landscape-page2.png',480,360)],
     ['Native source books and saved anchors are real; fixture recency/progress differ.',
      'Canonical partial pages preserve column pitch; native receipts prove 12/15 caps and 3 pages.'])
    sheet('B-home-fallback.png','B. Hidden shelf and source metadata variation',[
     ('57C hidden shelf',DESIGN/'57C.png',NATIVE/'home-hidden.png',360,480),
     ('Explicit subtitle, long title, missing author and artwork',DESIGN/'57C-metadata.png',NATIVE/'home-metadata.png',360,480)],
     ['The variation is an original native Markdown fixture; no missing metadata is fabricated.'])
    sheet('C-book-menu-details.png','C. Book menu, read-only Details and Synopsis',[
     ('Adaptive actions (Library canonical / Home native caller)',DESIGN/'60A.png',NATIVE/'book-menu.png',360,480),
     ('60C full identity and complete file path',DESIGN/'60C.png',NATIVE/'book-details.png',360,480),
     ('Synopsis, representative first page',DESIGN/'synopsis.png',NATIVE/'synopsis.png',360,480)],
     ['Menu row capacity follows caller height. Status, path and description reflect each source.',
      'Native synopsis uses actual EPUB description; long-content receipts verify page two.'])
