#!/usr/bin/env python3
"""At most four I4.6.C comparisons, reusing the accepted comparison compositor."""
import importlib.util
from pathlib import Path
from PIL import Image
spec=importlib.util.spec_from_file_location('i46_comparison',Path(__file__).with_name('compare-i46.py'))
compare=importlib.util.module_from_spec(spec);spec.loader.exec_module(compare)
ROOT=Path(__file__).resolve().parents[1];N=Path('/private/tmp/verso-i46-library');D=Path('/private/tmp/verso-i46c-design')
compare.OUT=ROOT.parent/'Verso Reader Redesign/artifacts/i46c';compare.OUT.mkdir(parents=True,exist_ok=True)
compare.sheet('A-hybrid-folders.png','A. Hybrid Folders and independent pane pagination',[
 ('58A portrait / native mixed page two',D/'58A.png',N/'hybrid-main-page2.png',360,480),
 ('58B landscape',D/'58B.png',N/'hybrid-landscape.png',480,360)],
 ['Equivalent physical-folder/book structure; real native EPUB art and folder names differ.',
  'Structured receipts verify separate page owners, recursive counts and whole shelf targets.'])
compare.sheet('B-browse-collections.png','B. Flat books, virtual collections and Browse by',[
 ('58C All books',D/'58C.png',N/'browse-books.png',360,480),
 ('58D Genres',D/'58D.png',N/'browse-genres.png',360,480),
 ('58E Browse by',D/'58E.png',N/'browse-picker.png',360,480)],
 ['Native metadata/group suppression/counts are source facts, not copied canonical values.'])
compare.sheet('C-list-search.png','C. Editorial List and temporary Search',[
 ('59A portrait List',D/'59A.png',N/'list-portrait.png',360,480),
 ('59B landscape List Search',D/'59B.png',N/'search-list-landscape.png',480,360),
 ('59C Tiles Search with shared keyboard',D/'59C.png',N/'search-tiles-keyboard.png',360,480)],
 ['Actual native title/author/result counts differ; pager and keyboard reservations are measured.',
  'No partially clipped result targets. Short landscape Tiles/keyboard fit remains documented.'])
# The only Home comparison is the amended dock; unchanged Home content is omitted.
for source,target in [(D/'57A.png',D/'57A-dock.png'),(N/'home-dock.png',N/'home-dock-only.png')]:
    image=Image.open(source);image.crop((0,round(image.height*435/480),image.width,image.height)).save(target)
compare.sheet('D-sort-dock.png','D. Adaptive Sort & view and shared portrait dock',[
 ('59D right-docked Sort & view',D/'59D.png',N/'sort-view-landscape.png',480,360),
 ('57A shared trailing passive dots; viewport-centered tabs',D/'57A-dock.png',N/'home-dock-only.png',360,45)],
 ['The dock crop omits unchanged Home/Details/Reader content; Empty folders alignment is unchanged.'])
