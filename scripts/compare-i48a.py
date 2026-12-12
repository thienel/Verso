#!/usr/bin/env python3
"""Exactly three representative I4.8.A comparison sheets; existing shared compositor."""
from pathlib import Path
import importlib.util
spec=importlib.util.spec_from_file_location('i46_compare',Path(__file__).with_name('compare-i46.py'))
mod=importlib.util.module_from_spec(spec);spec.loader.exec_module(mod)
mod.OUT=mod.ROOT.parent/'Verso Reader Redesign/artifacts/i48a';mod.OUT.mkdir(parents=True,exist_ok=True)
n=Path('/private/tmp/verso-i48a');d=Path('/private/tmp/verso-i48a-design')
mod.sheet('A-shell-category-search.png','A. Settings root, category and actual native Search',[
 ('68A / six roots, portrait',d/'68A.png',n/'68A.png',360,480),
 ('68B / same six-root order, landscape',d/'68B.png',n/'68B.png',480,360),
 ('68C / editorial Display index; later details retain safe native owners',d/'68C.png',n/'68C.png',360,480),
 ('Search / "page"; actual capabilities and native inventory determine results',d/'search.png',n/'search.png',360,480)],
 ['Canonical fixtures are illustrative; native Search excludes Reader-only and unavailable destinations.',
  'Root uses explicit Close per the owner navigation contract; the historical canonical specimen shows Back.',
  'Display detail adoption remains B; dictionary/system details D; network/services remain I4.9.'])
mod.sheet('B-reading-controls.png','B. Reading and native Reading controls',[
 ('69A / actual Light, Hanging On and Progress sync Off defaults',d/'69A.png',n/'69A.png',360,480),
 ('68D / landscape complete-group pagination through Universal Pagination',d/'68D.png',n/'68D.png',480,360),
 ('69B / existing hardware capability exposes the native page-button preference',d/'69B.png',n/'69B.png',480,360)],
 ['Native defaults come from Settings; browser Hanging punctuation and capability values are fixtures.',
  'Native layer keeps next-book typography through rotation; no document position or Return mutation.'])
mod.sheet('C-highlights-picker.png','C. Highlight defaults and the shared tap-zone picker',[
 ('69C / equal-weight annotation treatment, one trailing selected checkmark',d/'69C.png',n/'69C.png',360,480),
 ('Tap zones / all three proportional diagrams follow the current orientation',d/'tap-picker.png',n/'tap-picker.png',480,360)],
 ['Color remains hidden on grayscale without clearing stored metadata. Existing annotations are unchanged.',
  'Additional color/button, failed-write, restart, legacy and unknown-field states use structured evidence.'])
