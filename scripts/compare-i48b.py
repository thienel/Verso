#!/usr/bin/env python3
"""Exactly four I4.8.B canonical/native sheets; centralized existing compositor."""
from pathlib import Path
import importlib.util
spec=importlib.util.spec_from_file_location('i46_compare',Path(__file__).with_name('compare-i46.py'))
m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
m.OUT=m.ROOT.parent/'Verso Reader Redesign/artifacts/i48b';m.OUT.mkdir(parents=True,exist_ok=True)
n=Path('/private/tmp/verso-i48b');d=Path('/private/tmp/verso-i48b-design')
m.sheet('A-dark-refresh.png','A. Dark mode and Screen refresh',[
 ('70A / native Off, Balanced; light cadence remains independent',d/'70A.png',n/'70A.png',360,480),
 ('70C / Never default and capability-filtered experimental animation',d/'70C.png',n/'70C.png',480,360)],
 ['Native controls use current Store values; no physical animation or waveform success is implied.',
  'Dark presets own four native fields; legacy cadence and manual hidden-field retention use receipts.'])
m.sheet('B-interface-orientation.png','B. Interface preferences and Orientation',[
 ('Installed fonts / actual registered native families; Inter first',d/'font.png',n/'font.png',360,480),
 ('Keyboard / seven approved choices, native ordering and last-layout protection',d/'keyboard.png',n/'keyboard.png',360,480),
 ('Orientation / simulator Oasis sensor exposes the retained Auto-rotate control',d/'orientation.png',n/'orientation.png',360,480)],
 ['Native sensor capability differs from canonical no-sensor fixture; hidden values are preserved.',
  'Shared font rebuild, caller restoration and collection swipe use production owners and tests.'])
m.sheet('C-sleep-fit.png','C. Sleep screen and shared Fit/Fill explanation',[
 ('70D / independent fits; actual no-ready cover fallback replaces fixture counts',d/'70D.png',n/'70D.png',360,480),
 ('Representative Cover fit picker / same shared explanation for Picture fit',d/'fit-picker.png',n/'fit-picker.png',360,480)],
 ['Native picture preparation/counts come from the Library worker; no fixture success is fabricated.',
  'Cover fit does not reprepare pictures; rendering, PNG/JPEG limits and natural order stay native.'])
m.sheet('D-discovery-import.png','D. TXT discovery and KOReader reading-progress import',[
 ('71A / On, 50 KB native defaults; unchanged draft has disabled Save',d/'71A.png',n/'71A.png',360,480),
 ('71B / actual isolated local scope and consent counts; no annotations or sessions',d/'71B.png',n/'71B.png',480,360)],
 ['Canonical example counts differ from the actual native fixture; each native checked book is classified once.',
  'Receipts cover confirmed FIFO writes, repeats, local/source/scope conflicts, cancellation and recovery.',
  'Flowing locations use native identity/version/syntax mapping; offline DOM resolution is a known limit.'])
