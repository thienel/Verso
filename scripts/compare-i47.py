#!/usr/bin/env python3
"""Exactly three Statistics review sheets. Existing frozen references are reused."""
from pathlib import Path
import importlib.util
spec=importlib.util.spec_from_file_location('i46_compare',Path(__file__).with_name('compare-i46.py'))
mod=importlib.util.module_from_spec(spec);spec.loader.exec_module(mod)
mod.OUT=mod.ROOT.parent/'Verso Reader Redesign/artifacts/i47';mod.OUT.mkdir(parents=True,exist_ok=True)
n=Path('/private/tmp/verso-i47');art=mod.ROOT.parent/'Verso Reader Redesign/artifacts';st=art/'phase6-st-refinement'
mod.sheet('A-overview-goal.png','A. Overview and immediate durable reading goal',[
 ('63A / portrait - four native chart spans verified in structured receipts',st/'63A.png',n/'63A.png',360,480),
 ('63B / landscape - centered navigation rail and current-interval outline',st/'63B.png',n/'63B.png',480,360),
 ('63C / immediate goal editor - real failed-write and Retry tested separately',st/'63C.png',n/'63C.png',360,480)],
 ['Accepted references retain their illustrative 6 December clock; native uses its actual local-date journal fixtures.',
  'Values are independent real journal aggregates. Native font shaping is retained; no Reader/Home recaptures.'])
mod.sheet('B-calendar-sessions.png','B. Complete six-week month and recorded daily sessions',[
 ('64A / portrait - six-week November, month controls BELOW all date rows',st/'64A.png',n/'64A.png',360,480),
 ('64B / landscape - six-week November with the same intrinsic centered block',st/'64B.png',n/'64B.png',480,360),
 ('64C / daily reading log - four real sessions, complete rows, no unnecessary footer',art/'v6.2-composition/final/64C.png',n/'64C.png',360,480)],
 ['The portrait reference selects December; native deliberately exercises the six-week November geometry.',
  'Dates and times come from recorded local dates/offsets. Leap years, clock, partial and reload use structured tests.'])
mod.sheet('C-books-history.png','C. All / Finished and lifetime Reading History',[
 ('65A / All - four retained reading identities, including removed and untimed records',art/'v6.3-checkpoint/approved/65A.png',n/'65A.png',360,480),
 ('65B / Finished - native latest-finish ordering and ST05 secondary dates',st/'65B.png',n/'65B.png',480,360),
 ('65C / lifetime Reading History - 19 sessions and shared Universal Pagination',st/'65C.png',n/'65C.png',360,480)],
 ['Native original fixtures have no embedded artwork, so existing cache misses use the approved blank spine.',
  'Recorded names survive missing Library entries. Untimed finishes do not invent duration, pages or reading dates.',
  'Exceptionally tall session/list rows expose a fit error without painting into navigation; physical policy remains open.'])
