#!/usr/bin/env python3
"""Two representative sheets, with final-binary and simulated-owner provenance separated."""
from pathlib import Path
import importlib.util
spec=importlib.util.spec_from_file_location('compare',Path(__file__).with_name('compare-i46.py'))
m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
m.OUT=m.ROOT.parent/'Verso Reader Redesign/artifacts/i49a';m.OUT.mkdir(parents=True,exist_ok=True)
n=Path('/private/tmp/verso-i49a');d=Path('/private/tmp/verso-i49a-design');f=Path('/private/tmp/verso-i49r-fixtures')
m.sheet('A-connections.png','A. Connections Settings and grouped Drawer',[
 ('Settings portrait / direct radio and Automatic policy are separate',d/'settings.png',n/'settings.png',360,480),
 ('Settings landscape / consecutive services, File transfer, then Wi-Fi policy',d/'settings-wide.png',n/'settings-wide.png',480,360),
 ('Grouped portrait / content-sized top panel',d/'grouped.png',n/'grouped.png',360,480),
 ('Grouped landscape / full-height 288 logical px right panel',d/'grouped-wide.png',n/'grouped-wide.png',480,360)],
 ['Native readings, capabilities and available prerequisites differ from illustrative canonical values.',
  'Right: actual desktop binary with simulated platform radios/SSH; no Kindle or Linux-process acceptance.'])
m.sheet('B-pending-and-recovery.png','B. Pending, recovery, Unknown, unavailable, failure and shared widgets',[
 ('Pending Off / last confirmed On, no duplicate radio action',d/'pending-off.png',f/'pending-off-panel-portrait.png',360,480),
 ('Recovery / one admitted attempt, confirmed Off retained, running SSH preserved',d/'recovering.png',f/'recovering-panel-portrait.png',360,480),
 ('Unknown and unavailable / landscape dark, truthful actual reading/prerequisite reasons',d/'unknown-unavailable.png',f/'unknown-unavailable-panel-wide-dark.png',480,360),
 ('Failed radio Off / dependencies stay stopped; confirmed actual radio remains On',d/'failure.png',f/'failure-panel-portrait.png',360,480),
 ('Bluetooth reversal / individual widgets retain confirmed On and fixed geometry',d/'bluetooth-reversible.png',f/'bluetooth-reversible-widgets-portrait.png',360,480)],
 ['Right: production renderer using actual controller states from injected deterministic adapters.',
  'These are native fixture renders, separate from final-binary scenarios and physical hardware evidence.',
  'Full reasons remain in Settings/grouped feedback; individual widget text uses accepted bounded geometry.'],
 subtitle='Static canonical fixture (left) / native renderer + simulated owner state (right)')
