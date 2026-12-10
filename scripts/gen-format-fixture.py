#!/usr/bin/env python3
"""Original publisher-CSS EPUB; deterministic, redistributable, no private text."""
from pathlib import Path
from zipfile import ZipFile, ZipInfo, ZIP_STORED

OUT = Path(__file__).resolve().parents[1] / 'crates/verso/tests/fixtures/publisher-format.epub'
FILES = {
'mimetype': 'application/epub+zip',
'META-INF/container.xml': '''<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>''',
'book.opf': '''<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">verso-publisher-format</dc:identifier><dc:title>The Surveyor's Notebook</dc:title><dc:creator>Verso fixtures</dc:creator><dc:language>en</dc:language></metadata><manifest><item id="css" href="book.css" media-type="text/css"/><item id="base" href="base.css" media-type="text/css"/><item id="toc" href="toc.ncx" media-type="application/x-dtbncx+xml"/>''' + ''.join(f'<item id="c{i}" href="c{i}.xhtml" media-type="application/xhtml+xml"/>' for i in range(3)) + '''</manifest><spine toc="toc">''' + ''.join(f'<itemref idref="c{i}"/>' for i in range(3)) + '</spine></package>',
'base.css': '''body { margin: 12px 19px 14px 23px; padding: 7px 11px 9px 13px; }
p { text-align: justify; text-indent: 1.7em; margin: 0.3em 0 0.9em; }
h1 { text-align: center; text-indent: 0; margin: 0.8em 0 0.6em; }
blockquote { text-align: left; text-indent: -0.5em; margin-top: 1.1em; margin-bottom: 1.3em; }
blockquote p { text-indent: -0.4em; margin-top: 0.2em; margin-bottom: 0.7em; }
.first { text-indent: 0; margin-top: 0; }
.centered { text-align: center; text-indent: 0; }
.signature { text-align: right; text-indent: 0; }
.ragged { text-align: left; }
.chapter-end { text-align: end; text-indent: 0; }
''',
'book.css': '''@import url("base.css");
/* Unrelated publisher formatting must stay off when only Format is inherited. */
body { font-size: 125%; color: #383838; }
h1 { font-size: 180%; }
p.decorated { font-size: 120%; font-weight: bold; letter-spacing: 0.08em; }
p.specific { text-indent: 2.3em !important; margin-bottom: 1.4em !important; }
''',
}
chapters = [
('Across the inlet', [
('first', 'Firstmark At dawn, Mara opened the survey book on the harbour wall. The tide had withdrawn far enough to expose a line of stones that no map recorded.'),
('', 'Bodymark She measured from the old iron ring to the nearest stone, holding the tape above a pool where small silver fish turned in the clear water. Each number went into the left column; each uncertainty went into the right.'),
('centered', 'Centermark A pause at low water'),
('signature', 'Rightmark Mara, field surveyor'),
('ragged', 'Ragmark The ferryman remembered a winter when the channel had frozen. He described a path across the inlet, but warned that memory could join two different shores into one convenient story.'),
('specific', 'Specificmark Mara drew both possible paths. A good notebook, her teacher had said, leaves room for the next observer to disagree.'),
('decorated', 'Decoratedmark Before the boat returned, she checked the first measurement against a second fixed point. The two readings agreed within the width of her pencil line.'),
('chapter-end', 'Endmark End of the morning survey'),
]),
('The borrowed compass', [
('first', 'Secondmark The compass belonged to the village school. Its brass case carried a shallow dent and the initials of someone who had left the island many years before.'),
('', 'Needlemark On the workshop table the needle wandered. Mara moved the instrument away from a box of nails, waited for it to settle, and wrote down the difference.'),
('ragged', 'Windowmark Through the open window came the sound of a plane smoothing a cedar board. The carpenter listened to her question and pointed toward the ridge above the houses.'),
('centered', 'Ridgepoint Three bearings, one landmark'),
('', 'Hillmark From the ridge she could see the harbour stones, the school roof, and a white tower beyond the inlet. She marked each bearing before the afternoon haze erased the far shore.'),
]),
('Returning the notebook', [
('first', 'Thirdmark The final page held no conclusion. It held a date, the state of the tide, and a small sketch showing exactly where the first measurement began.'),
('', 'Reportmark At the school Mara placed the compass beside the notebook. The children compared the sketch with the inlet outside and immediately found a tree she had forgotten to draw.'),
('specific', 'Questionmark She added the tree in a different pencil. Tomorrow another observer could follow her route, repeat her measurements, and discover what the notebook had missed.'),
('signature', 'Closingmark Field notes complete'),
])]
for i, (title, paragraphs) in enumerate(chapters):
    FILES[f'c{i}.xhtml'] = f'''<html xmlns="http://www.w3.org/1999/xhtml"><head><title>{title}</title><link rel="stylesheet" href="book.css"/><style>.inline-sheet {{ text-align: center; text-indent: 0; }}</style></head><body><h1>Headingmark{i} {title}</h1>''' + ''.join(f'<p class="{cl}">{text}</p>' for cl,text in paragraphs) + '''<blockquote><p>Quotemark Keep the uncertain reading beside the clear one; both belong to the same landscape.</p></blockquote><p class="inline-sheet">Sheetmark Internal stylesheet alignment</p><p style="text-align: right !important; text-indent: 0; margin-bottom: 17px; font-size: 150%;">Inlinemark Inline publisher signature</p>''' + '<!-- Cache-size padding, without artificial reading text: ' + ('survey-fixture ' * 3000) + '--></body></html>'
FILES['toc.ncx'] = '<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head/><docTitle><text>Notebook</text></docTitle><navMap>' + ''.join(f'<navPoint id="n{i}" playOrder="{i+1}"><navLabel><text>{ch[0]}</text></navLabel><content src="c{i}.xhtml"/></navPoint>' for i,ch in enumerate(chapters)) + '</navMap></ncx>'
with ZipFile(OUT, 'w', ZIP_STORED) as epub:
    for name, text in FILES.items():
        info = ZipInfo(name, (2026, 12, 11, 0, 0, 0))
        info.compress_type = ZIP_STORED
        epub.writestr(info, text)
print(OUT)
