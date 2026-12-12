#!/usr/bin/env python3
"""At most two focused refinement sheets, reusing the shared review compositor."""
from pathlib import Path
import importlib.util
spec=importlib.util.spec_from_file_location('comparison',Path(__file__).with_name('compare-i46.py'))
mod=importlib.util.module_from_spec(spec);spec.loader.exec_module(mod)
mod.OUT=mod.ROOT.parent/'Verso Reader Redesign/artifacts/i48a-refinement';mod.OUT.mkdir(parents=True,exist_ok=True)
n=Path('/private/tmp/verso-i48ar');d=Path('/private/tmp/verso-i48ar-design')
mod.sheet('A-controls-picker.png','A. Approved Reading controls and adaptive Tap zones picker',[
 ('Reading controls / portrait',d/'69A.png',n/'controls-portrait.png',360,480),
 ('69B / landscape, existing native page-button capability',d/'controls-landscape.png',n/'controls-landscape.png',480,360),
 ('Tap zones / portrait horizontal options',d/'picker-portrait.png',n/'picker-portrait.png',360,480),
 ('Tap zones / landscape equal-height rows',d/'picker-landscape.png',n/'picker-landscape.png',480,360)],
 ['Approved 00c9d155 geometry; shared 9px diagram labels and full 13px option labels.',
  'Native bookmark hit target stays 12 mm; the marker in diagrams is schematic.',
  'Native grayscale/font rasterization and hardware capability differ from browser fixtures.'])
mod.sheet('B-search-native-entry.png','B. Search aliases, root Close and production menu entry',[
 ('68A / approved root Close, child Back unchanged',d/'68A.png',n/'root-portrait.png',360,480),
 ('Search / page; actual registry retains Home progress and current-value context',d/'search.png',n/'search-portrait.png',360,480),
 ('Native / native: direct Top Drawer (left), Reading Menu (right), portrait',n/'top-portrait-standard-True.png',n/'menu-portrait-standard-True.png',360,480),
 ('Native / native: direct Top Drawer (left), Reading Menu (right), landscape',n/'top-landscape-standard-True.png',n/'menu-landscape-standard-True.png',480,360)],
 ['Rows 3-4 show two production owners; they are interaction evidence, not canonical comparisons.',
  'Existing Top Drawer presentation is retained. Adaptive redesign remains I4.8.C.',
  'Structured receipts cover all 12 native combinations and dismissal without page turns.'])
