#!/usr/bin/env python3
"""Exactly four canonical/native I4.8.D comparison sheets."""
from pathlib import Path
import importlib.util
spec=importlib.util.spec_from_file_location('i46_compare',Path(__file__).with_name('compare-i46.py'))
m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
m.OUT=m.ROOT.parent/'Verso Reader Redesign/artifacts/i48d';m.OUT.mkdir(parents=True,exist_ok=True)
n=Path('/private/tmp/verso-i48d');d=Path('/private/tmp/verso-i48d-design');f=Path('/private/tmp/verso-i48d-fixture')
m.sheet('A-dictionary-sets.png','A. Dictionary sets, ordering and complete names',[
 ('72A / primary sets and independent resource inventory',d/'72A.png',n/'sets.png',360,480),
 ('72B / independent details, switch, Up and Down',d/'72B.png',n/'set-wide.png',480,360),
 ('Existing portrait long-name fixture / complete active and Off names',d/'long-names.png',n/'set-long.png',360,480),
 ('72A family / actual multiple-language summary, including an unmapped code',d/'72A.png',n/'sets-summary.png',360,480)],
 ['Native names, counts and pages come from disposable StarDict resources.',
  'Whole-row pagination preserves type size and independent 44 px targets.'])
# Preserve the portrait canonical's aspect in a landscape comparison cell.
from PIL import Image
ref=Image.new('RGB',(480,360),'#eeeeee');ref.paste(Image.open(d/'72D.png').convert('RGB').resize((270,360)),(105,0));ref.save(f/'pack-portrait-reference.png')
m.sheet('B-resources-and-catalog.png','B. Resources, actual catalog and pack details',[
 ('Installed resources / separate inventory and actual locations',d/'72A.png',n/'installed.png',360,480),
 ('72C / verified signed fixture rendered by the native catalog owner',d/'72C.png',f/'catalog.png',360,480),
 ('72D / verified fixture metadata and effective language destination',d/'72D.png',f/'pack.png',360,480),
 ('72D portrait reference (aspect retained) / native landscape license metadata page',f/'pack-portrait-reference.png',f/'pack-wide.png',480,360),
 ('Shared placement choice / native Fixed default, existing Boolean',d/'placement-picker.png',n/'placement-picker.png',360,480)],
 ['Runtime catalog/jobs remain gated; right catalog/pack images are verified native test-fixture renders.',
  'Unframed inventory/placement reuse shared controls; reference is family context.'],
 'Canonical reference (left) / native owner evidence (right; fixture rows identified)')
m.sheet('C-translation.png','C. Translation provider and credential presence',[
 ('73A / Google without saved key',d/'73A.png',n/'google-empty.png',360,480),
 ('73B / DeepL saved Free key, compact independent actions',d/'73B.png',n/'deepl-saved.png',480,360),
 ('73B family / Literata interface and native dark polarity, same saved-key owner',d/'73B.png',n/'translation-alt.png',480,360)],
 ['Synthetic credential text never appears in screenshots or structured receipts.',
  'Four combinations and Save/Cancel/failure use production-owner test receipts.'])
m.sheet('D-system-support.png','D. System and support, Updates and Downloads',[
 ('74A / default capability-filtered System & support',d/'74A.png',n/'system.png',360,480),
 ('74B / actual version/build and separate Check automatically',d/'74B.png',n/'updates.png',360,480),
 ('74C / unavailable remote service, compact empty view',d/'74C.png',n/'downloads.png',360,480),
 ('74C family / disposable local installed record; remote jobs remain gated',d/'74C.png',n/'downloads-local.png',360,480)],
 ['Native NETWORK_UPDATES=false is preserved; fixture modules/rollback are illustrative.',
  'Local installed fixture is state-only evidence; no installation/restart/rollback success is claimed.'])
