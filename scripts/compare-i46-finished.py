#!/usr/bin/env python3
"""Exactly two lean Finished V2 comparison sheets; reuse the established compositor."""
from pathlib import Path
import importlib.util
spec=importlib.util.spec_from_file_location('i46_compare',Path(__file__).with_name('compare-i46.py'))
mod=importlib.util.module_from_spec(spec);spec.loader.exec_module(mod)
mod.OUT=mod.ROOT.parent/'Verso Reader Redesign/artifacts/i46f';mod.OUT.mkdir(parents=True,exist_ok=True)
n=Path('/private/tmp/verso-i46-finished');d=Path('/private/tmp/verso-i46-finished-design')
mod.sheet('A-composition.png','A. Finished V2 - frozen composition, shortcuts and explicit indices',[
 ('23A / portrait - two verified same-series recommendations',d/'two-portrait.png',n/'two-portrait.png',360,480),
 ('23D / landscape - stacked cards and anchored navigation',d/'two-landscape.png',n/'two-landscape.png',480,360)],
 ['Left: accepted canonical fixtures. Right: final native production binary with original Markdown books.',
  'Native title covers reflect absent source artwork. Time is read from the isolated saved-state fixture.',
  'Native long creator credit truncates before the protected Book suffix; real explicit indices are 1/2/3.'])
mod.sheet('B-adaptive-empty.png','B. Adaptive cards and truthful empty states',[
 ('One card, full available width - portrait',d/'one-portrait.png',n/'one-portrait.png',360,480),
 ('One card - landscape footer remains in place',d/'one-landscape.png',n/'one-landscape.png',480,360),
 ('Zero cards: canonical verified completion / native DNF-blocked generic message',d/'zero-portrait.png',n/'zero-generic.png',360,480),
 ('Zero cards: canonical and native verified complete, nonempty Library',d/'zero-portrait.png',n/'zero-all-finished.png',360,480)],
 ['Additional permutations, direct opening, save failure/retry and preference isolation use structured receipts.',
  'No empty shortcut slots, Read next heading or associated dividers remain with zero recommendations.',
  'Actual native document text, title covers and metadata differ from illustrative canonical books.'])
