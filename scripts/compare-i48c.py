#!/usr/bin/env python3
"""Exactly four representative canonical/native I4.8.C comparison sheets."""
from pathlib import Path
import importlib.util
spec=importlib.util.spec_from_file_location('i46_compare',Path(__file__).with_name('compare-i46.py'))
m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
m.OUT=m.ROOT.parent/'Verso Reader Redesign/artifacts/i48c';m.OUT.mkdir(parents=True,exist_ok=True)
n=Path('/private/tmp/verso-i48c');d=Path('/private/tmp/verso-i48c-design')
m.sheet('A-shared-drawer.png','A. Shared adaptive drawer',[
 ('Portrait / shared header, Light then Warmth, equal widget rows',d/'25A.png',n/'portrait.png',360,480),
 ('Landscape / full-height 288 logical px right panel',d/'25B.png',n/'landscape.png',480,360)],
 ['The native Home and canonical reading fixtures retain their underlying geometry.',
  'Native values, battery, time and glyphs come from production owners; no physical hardware success is claimed.'])
m.sheet('B-adaptive-capacity.png','B. Visibility, capability exceptions and full capacity',[
 ('Quick controls disabled / header and supported lighting remain',d/'disabled.png',n/'disabled.png',480,360),
 ('One visible from three configured / unsupported choices remain stored',d/'capability.png',n/'capability-1.png',480,360),
 ('Nine widgets, dark / complete targets and scoped contrast, no scrolling',d/'maximum-dark.png',n/'maximum-dark.png',480,360)],
 ['Native capability exception uses a real Basic profile; configured choice order remains unchanged.',
  'Native 16-level grays and INK_FILL are retained; service fixtures do not certify hardware success.'])
m.sheet('C-child-panels.png','C. Connections and Orientation children',[
 ('Connections / confirmed native state, truthful I4.9 Wi-Fi boundary',d/'66A.png',n/'connections.png',360,480),
 ('Orientation / four independent manual targets and conditional Auto-rotate',d/'orientation.png',n/'orientation.png',360,480)],
 ['Both children use top/right anchoring and consumed one-level dismissal; landscape receipts verify 288 px.',
  'Connections rows grow for real unavailable reasons/endpoints; fixtures do not establish service success.'])
m.sheet('D-widget-editor.png','D. Selected, Available, pagination and persistence recovery',[
 ('Selected / saved ranks and independent Remove, Up and Down targets',d/'67A.png',n/'selected.png',360,480),
 ('Landscape page two / measured four-row paged capacity',d/'67B.png',n/'selected-paged.png',480,360),
 ('Available / actual supported unselected candidates; Add appends',d/'67C.png',n/'available.png',360,480),
 ('Failed save / confirmed configuration and navigation context retained',d/'save-failure.png',n/'save-failure.png',360,480)],
 ['Canonical and native fixture choices/capabilities differ; native raw preferences and outcomes are authoritative.',
  'Native failure uses the real atomic writer obstruction; Retry/restart and legacy cases have structured receipts.'])
