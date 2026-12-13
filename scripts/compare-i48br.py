#!/usr/bin/env python3
"""Update only B/C/D using the established canonical/native review compositor."""
from pathlib import Path
import importlib.util
spec=importlib.util.spec_from_file_location('i46_compare',Path(__file__).with_name('compare-i46.py'))
m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
m.OUT=m.ROOT.parent/'Verso Reader Redesign/artifacts/i48b'
n=Path('/private/tmp/verso-i48br');d=Path('/private/tmp/verso-i48br-design')
m.sheet('B-interface-orientation.png','B. Interface refinements',[
 ('Interface font / actual installed inventory and native family previews; Inter first',d/'font.png',n/'font.png',360,480),
 ('Keyboard / last enabled label and toggle muted together; remains on',d/'keyboard.png',n/'keyboard.png',360,480)],
 ['B-R01/B-R02: native Store/font rebuild, fallback and keyboard owners remain authoritative.',
  'Get fonts reuses native Downloads and its signed catalog/install checks; no new download service.',
  'Unchanged Orientation evidence remains historical at application source 46ae1312.'])
m.sheet('C-sleep-fit.png','C. Shared Fit/Fill rows',[
 ('Cover fit portrait / complete rows, same proportional source/frame, guidance below',d/'fit-picker.png',n/'fit-picker.png',360,480),
 ('Cover fit landscape / same right panel and component for Picture fit',d/'fit-picker-wide.png',n/'fit-picker-wide.png',480,360)],
 ['B-R03: Fit contains the complete image; Fill doubles both axes and center-crops the same source.',
  'Native Store leaves and cover/picture preparation/rendering remain independent.',
  'Unchanged sleep behavior evidence remains historical at application source 46ae1312.'])
m.sheet('D-discovery-import.png','D. Discovery footer and safe progress import',[
 ('71A / unchanged draft: compact disabled Save, guidance above, bottom action area',d/'71A.png',n/'71A.png',360,480),
 ('71B / actual two-book scope: one fixed-format Ready, one unverified EPUB protected',d/'71B.png',n/'71B.png',480,360)],
 ['B-R04/B-R05: actual paths/counts; scope, reasons and guidance precede compact consent.',
  'B-R06: no safe bounded native offline flowing-location resolver; such changed locations stay Need attention.',
  'PDF FIFO commits/repeats, cancellation, revision conflicts and retained reading data use real owners/tests.'])
