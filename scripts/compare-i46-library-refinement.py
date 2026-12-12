#!/usr/bin/env python3
"""Exactly three C01–C07 sheets using the existing review compositor."""
import importlib.util
from pathlib import Path
spec=importlib.util.spec_from_file_location('i46_compare',Path(__file__).with_name('compare-i46.py'))
c=importlib.util.module_from_spec(spec);spec.loader.exec_module(c)
N=Path('/private/tmp/verso-i46c-refinement');D=Path('/private/tmp/verso-i46c-refinement-design')
c.OUT=Path(__file__).resolve().parents[2]/'Verso Reader Redesign/artifacts/i46c-refinement';c.OUT.mkdir(parents=True,exist_ok=True)
c.sheet('A-picker-sort.png','A. C01 / C03 / C04 - Browse by and Sort & view',[
 ('58E Browse by boundaries',D/'browse-picker.png',N/'browse-picker.png',360,480),
 ('59D inset active row and unified Tiles/List',D/'sort-landscape.png',N/'sort-landscape.png',480,360)],
 ['Only affected overlays are compared; native source book/folder fixtures differ.',
  'Portrait panel application and shared hit/gesture owners are verified in structured receipts.'])
c.sheet('B-search-portrait.png','B. C02 / C05 / C06 / C07 - Search portrait',[
 ('59C keyboard visible - no footer or pager',D/'portrait-keyboard.png',N/'portrait-keyboard.png',360,480),
 ('59C List / keyboard hidden - bottom scope, count and pagination',D/'portrait-hidden.png',N/'portrait-hidden.png',360,480),
 ('59C originating folder scope picker / keyboard retained',D/'portrait-scope-picker.png',N/'portrait-scope-picker.png',360,480)],
 ['Actual source titles, memberships and result counts are preserved, not copied from mockups.',
  'Search actions use the full viewport trailing inset; ordinary Library/rail geometry is restored on close.'])
c.sheet('C-search-landscape.png','C. C02 / C05 / C06 / C07 - Search landscape',[
 ('59B List / hidden keyboard - full-width results and bottom footer',D/'landscape-hidden.png',N/'landscape-hidden.png',480,360),
 ('59B group scope / keyboard visible - complete List rows',D/'landscape-keyboard.png',N/'landscape-keyboard.png',480,360)],
 ['No ordinary navigation rail or primary tabs are reserved in Search.',
  'The retained 139px Tiles row still cannot fit above the short-landscape keyboard.'])
