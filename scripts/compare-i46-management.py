#!/usr/bin/env python3
"""Exactly four lean I4.6.D canonical/native comparison sheets."""
import importlib.util,os
from pathlib import Path
spec=importlib.util.spec_from_file_location('i46_compare',Path(__file__).with_name('compare-i46.py'))
c=importlib.util.module_from_spec(spec);spec.loader.exec_module(c)
PREVIOUS=Path('/private/tmp/verso-i46d')
N=Path(os.environ.get('VERSO_I46D_NATIVE',str(PREVIOUS)));D=Path('/private/tmp/verso-i46d-design')
c.OUT=Path(__file__).resolve().parents[2]/'Verso Reader Redesign/artifacts/i46d';c.OUT.mkdir(parents=True,exist_ok=True)
c.sheet('A-menu-selection.png','A. Folder menu and multi-selection',[
 ('60B adaptive physical folder menu',D/'60B.png',PREVIOUS/'folder-menu.png',480,360),
 ('61A both-pane selection and contextual controls',D/'61A.png',N/'selection.png',360,480)],
 ['Native metadata, paths, supported counts and reading data are actual disposable fixtures.',
  'Independent paging, protected items, all/clear and rotation use structured native verification.'])
c.sheet('B-move-conflict.png','B. Move destinations and conflict resolution',[
 ('61B physical destination / entire book target disabled',D/'61B.png',N/'move-landscape.png',480,360),
 ('61C Skip / Keep both / Apply to all initially Off',D/'61C.png',N/'conflict.png',360,480)],
 ['Destination validation and mutations use the existing Library worker FIFO.',
  'Partial, cancellation, retry, sidecar ownership and persistence failures use isolated filesystem tests.'])
c.sheet('C-delete-naming.png','C. Delete confirmation and folder naming',[
 ('61D zero supported books still includes physical contents',D/'61D.png',PREVIOUS/'delete.png',360,480),
 ('61E Rename / one panel action owner and shared no-submit keyboard',D/'61E.png',N/'rename.png',360,480),
 ('61E same native editor in New folder mode',D/'61E.png',N/'new-folder.png',360,480)],
 ['The New folder row uses the approved 61E editor reference; its canonical Rename draft is retained.',
  'No destructive verification touches owner books; final source and binary receipts are recorded separately.'])
c.sheet('D-preferences-roots.png','D. Library preferences and caller-specific root picker',[
 ('62A Library & Home preferences',D/'62A.png',N/'preferences.png',360,480),
 ('62B isolated physical root picker',D/'62B.png',N/'root-picker.png',360,480)],
 ['Actual native host paths replace illustrative device paths; removal changes only watched coverage.',
  'Confirmed parent-to-child replacement preserves other roots, physical files and saved reading data.'])
