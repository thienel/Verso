## I5.2.B-A2 — scoped cleanup, owner review pending

The owner accepts A1 native `83f660975f7b047d1d5f802d7bf06dbbaed7b777` /
specifications `1d42175ccf42`, recorded prospectively at specifications
`c38e29f24fad805c9dbc2b3b5c2974d50b8123cb`.
[Acceptance](<../Verso Reader Redesign/specs/persistence-b-a1/acceptance.md>)
and [A2 report](<../Verso Reader Redesign/specs/persistence-b-a2/README.md>)
supersede historical pending-A1/no-A2 wording only. Option A stays legacy-only.
Dormant v1/v2 producers, ledger, replay and protocol Retry are retired; retain
checked reads/refusal, FIFO/BookWrite/ABA, sources, annotations, namespace exclusion,
A1 best-effort history feedback/bounded retry and conservative legacy Undo.
The R05 launcher, exact hashes and recovery guards remain unchanged; a new build
is not automatically admitted. A2, R01–R05 and overall I5.2.B are NOT ACCEPTED.
Preserve owner edits, historical evidence, independent D7/D8/physical gates,
166 IDs, 292 feedback records and NETWORK_UPDATES=false. No I5.2.C, PPW5, push,
PR, packaging or deployment. Stop for owner review after the scoped verification.

## I5.2.B-A1 — legacy Finished history, owner review pending

The owner prospectively approves Option A from simplification review `68a8167`.
[Separate decision](<../Verso Reader Redesign/specs/persistence-b-a1/owner-decision.md>)
`44bb4f1` supersedes historical mandatory lossless/protocol policies below only
prospectively. A1 separates required status from optional history results and
bounds retry to definite nonpublication or exact positive acknowledgement.
[Report and evidence](<../Verso Reader Redesign/specs/persistence-b-a1/README.md>):
628 focused / 2181 workspace pass, 0 failures; 3 / 7 ignored. fmt, strict workspace
Clippy, desktop/Kindle release and read-only ELF pass; nine inherited ARM warnings.
Protocol remains off; launcher policy is unchanged. Independent reading, annotation,
source and namespace protections remain. A1, R01–R05 and I5.2.B are NOT ACCEPTED.
Stop for owner review; no A2, I5.2.C, PPW5 or distribution. Earlier receipts stay historical.

## I5.2.B after R04 — R05 evidence, partial and blocked

[Review checkpoint](<../Verso Reader Redesign/specs/persistence-b-r05/README.md>) for application `fde73889a687d9a0eaba422d1be663f8558169f7`,
previous `4ba238faf8b6ae47eac0ab72f383f7882fbb67e9` and
bootstrap `6f0219b4278bd9183b675e88485e1a8bbd982b0b`.
The owner approved the trusted bootstrap lifecycle subject to its stated
limits. Two reviewed Kindle application hashes admit only legacy formats.
Keep the trusted entry set outside slot changes. Rebuilds need fresh review.
No activation of Finished, no acceptance of I5.2.B or R01–R04. Production
rejects BookState v1 and Books v2. The gated application owners run on
disposable fixtures. Close D7, retry identity, admission and lifecycle gaps
before activation. Stop for owner review before I5.2.C or PPW5.

Current workspace 2170/0/7, focused 617/0/3. Desktop and Kindle builds,
read-only ELF, strict Clippy and fmt passed. Nine inherited ARM warnings.
Host release probes 67/0. Launcher fork paths 22/0 and authority 43/0.
Sampled legacy baseline 102 cases with 11 inherited failed assertions.
Preserve all physical, provider, Linux, migration and distribution gates,
166 canonical design IDs, 292 immutable feedback records and NETWORK_UPDATES=false.

## I5.2.B-R04 — partial, blocked / NOT accepted

Tested native source `f7463d18cefed84d02b133aacf3da26fceb38b3a`.
[Report and evidence](<../Verso Reader Redesign/specs/persistence-b-r04/README.md>)
at specifications `7a79820d059bf718b079526aefe2d38dcacee05d`.
Production remains a legacy-only writer. Conservative Undo, source rechecks,
component path protection and bounded status reacknowledgement are active.
BookState v1, Books v2, ordered replay and drain are test-build evidence only.
Do not activate before trusted candidate admission and D7 closure. The new
decision concerns keeping trusted launcher entry paths through slot changes.
No blanket same-build rule or extra registry is approved. Retain the four
approved persistence policies. Direct historical manual launch is unsupported.

Host workspace 2,151/0/7, focused 585/0/3, strict Clippy, fmt, desktop and
Kindle release builds and read-only ELF passed. Nine inherited ARM warnings.
Fork paths 22/0 and authority 22/0. Sampled legacy 102 cases with 11 inherited
failed assertions. Independent reviews were source-only. Keep every physical,
provider, report, Linux and migration gate, 166 design IDs, 292 immutable
feedback records and NETWORK_UPDATES=false. No acceptance of B or R01–R04.
Stop before I5.2.C, PPW5, distribution, deployment or release.

## I5.2.B-R03 — bounded source admission, incomplete / NOT accepted

Production `02a0bd95dd83fb3085be910a105a8c349ef567b7`; specifications/evidence
`e67f25f597b889498baf1b3decfaa8a13ba6ddff`. [Handoff](<../Verso Reader Redesign/specs/persistence-b-r03/README.md>)
records native BookWrite source/index admission, managed-source Files refusal,
streamed identity/token rechecks, dictionary resource guards and pre-service
legacy-only format admission. Workspace 2,121/0/7, fmt, strict workspace Clippy,
desktop/Kindle release and read-only ELF pass; nine inherited ARM warnings remain.
One independent read-only reviewer sealed 16 source hashes,4 actual release binaries,
32 raw logs,14 byte pairs,2 negative controls and7 release-entry cases. Fork launcher
22/0; sampled legacy102 cases/11 inherited failed assertions is NOT green or
new-protocol rollback proof. Host evidence is not physical validation.

Launcher capability declaration/handoff is a stopped section-8 contract proposal;
compatible rollback remains unresolved and no candidate is certified. Protocol
v1/v2/drain/replay/migration/exact Undo remains unimplemented/inactive R04 work.
D7 and B/R01/R02/R03 are not closed or accepted. Four persistence policies and
R03/R04 split are already approved; no policy reapproval required. Preserve owner
work,166 IDs,292 records, NETWORK_UPDATES=false, isolation/consent/Recovery and all
inherited Linux mDNS,physical/provider/migration/report/restoration/distribution gates.
Direct Open >128 MiB/unmatched limits remain temporary parity work. No R04/C/PPW5,
push, PR, merge/rebase, deployment, packaging or release. Stop for owner review of
this incomplete checkpoint and bounded compatibility contract. This AGENTS-only
handoff follows the verified source/builds and does not alter their binary identity.

## I5.2.B-R02 — bounded D7 admission correction, incomplete / NOT accepted

Production `391b09cb28120d7aeb878b34faff18c13efdd82e`; specifications/evidence
`2ec6d1164fc852d84ca07ea987c8dd5326047ad7`. [Handoff](<../Verso Reader Redesign/specs/persistence-b-r02/README.md>)
records kernel namespace ownership, checked direct Open Library authority,
prepublication raw LiveData refusal, namespace/sidecar management guards and
explicit temporary capability limits. Workspace 2,112/0/7, fmt, strict workspace
Clippy, desktop/Kindle release and read-only ELF pass; nine inherited ARM warnings
remain. One independent read-only reviewer sealed source, 2 negative controls,
4 byte fixtures, 4 actual release entry cases, 25 logs and actual binary hashes.
D7 lifecycle/all-writer physical-source pending drain and protocol-compatible
rollback remain incomplete. BookState v1/Books v2/replay/migration/exact Undo are
approved but unimplemented/inactive; A–M is unexecuted. No full D7/B/R01/R02 closure
or acceptance. Preserve owner work/history,166 IDs,292 records, NETWORK_UPDATES=false,
accepted corrections and all inherited physical/provider/distribution gates. No
C/PPW5, merge/rebase, push, PR, deployment, packaging or release. Stop for owner
review of this incomplete checkpoint, not a new policy approval gate. This handoff
changes AGENTS only after the verified production source and artifacts above.

## I5.2.B-R02 — owner policy checkpoint, NOT acceptance

The owner approves Option A BookState v1 / Statistics Books v2, preservation of
unidentified legacy Undo history, drain-before-Delete with identity recovery on
unmatched re-add, and protocol-aware all-mutator admission/compatible rollback.
[Separate decision record](<../Verso Reader Redesign/specs/persistence-b-r02/owner-decisions.md>).
These decisions do not accept B/R01/R02. Close D7 LiveData/desktop identity and
single-writer admission plus rollback protection before activating protocol writes.
Stop at a new policy/identity decision; preserve historical receipts and owner work.
NETWORK_UPDATES=false and every inherited gate remain. No C/PPW5, upstream
merge/rebase, push, PR, deployment, packaging or release. Stop for owner review.

## I5.2.B-R01 — bounded owner-review checkpoint, NOT accepted

Final production source `6961661d2d221b6bd3286444d4c6632a0abdecd0` follows
`eee7572c` (Store/FIFO/import/Statistics Retry); specifications/evidence
`ff248895f2ae90864ce4dad1aa6101167f992c65`.
[Writer/lifecycle matrix, stopped exact Finished proposal, D8/D4, independent
review and verification](<../Verso Reader Redesign/specs/persistence-b-r01/README.md>).
Owner approves single application writing/external edits only fully stopped and
conservative residual recovery; internal LiveData is not exempt. Locked changed
operations, shared in-memory ownership, exact stale Retry fences, published Stats
accounting and truthful Delete failures are implemented; no persistent schema.
Workspace 2,104 pass/0 fail/7 ignored; fmt, strict workspace Clippy, desktop/Kindle
release builds and read-only ELF pass at production source; nine ARM warnings stay.
Reviewer verified source/tests, actual binary hashes/stamps,62 logs and21 byte cases
read-only; main owns execution. D7 LiveData/direct desktop admission/identity still
blocks PPW5. Finished schema/legacy Undo/Delete/readd/protocol-aware rollback approval,
whole D8 and physical/migration/restoration/report/distribution gates remain open.
Preserve 166 IDs,292 immutable records, owner work, NETWORK_UPDATES=false, isolation,
Sync account/consent/default Off, B2 uncertainty and accepted I4/I5.1/A/B corrections.
B and R01 are not accepted, complete or PPW5-ready. No C/device testing, upstream
merge/rebase, push, PR, packaging, deployment or release. Stop for owner review.
This final handoff changes AGENTS only after validated production source/builds.

## I5.2.B — bounded persistence handoff, incomplete / not accepted

A acceptance was separately committed before B at native `29273737` /
specifications `c301a61`. Final production source is
`6a10b963addf204969716f9a6cc8458dd959e19e`; specifications/evidence
`0f1c3da0bb5982a31b53b39f0286ab0bba5eee34`.
[Ownership, failure matrices, decisions, regressions, independent read-only review,
preserved bytes and binary hashes](<../Verso Reader Redesign/specs/persistence-b/README.md>).
Corrections protect checked Open/prior sessions, FIFO authority, immutable annotation
semantics, acknowledged removal/moves, source-before-state cleanup and unsupported
PageLayout edits. Workspace 2,095 pass /0 fail /7 ignored; fmt, strict workspace
Clippy, desktop/Kindle release and read-only ELF pass. Nine ARM warnings remain.
Full D7 (external concurrency/direct desktop identity), Finished/Statistics durable
replay, whole D8 restart cleanup and legacy migration/reconciliation remain open.
This is NOT PPW5 readiness or physical durability proof. Keep Linux mDNS A–J before
I5.2.C acceptance/readiness and all physical/provider/restoration/distribution gates.
Preserve 166 IDs,292 immutable records, owner work, NETWORK_UPDATES=false, isolation,
Sync account/consent/default Off, B2 uncertainty and all accepted I4/I5.1/A behavior.
Stop for owner review. Do not accept B, start C/PPW5, merge/rebase, push, PR, deploy,
package or release. This handoff changes documentation only after validated source.

## I5.2.A local owner acceptance — 17 December 2026

The owner accepts and freezes I5.2.A at native
`90baabb9e56da58fe65aafa3c45d5fb7acbcbdf6` / specifications
`247d50d613b25c33c4231c1922eab317a49a2579`, including production
`e4a91d01`. This separate acceptance supersedes historical pending wording only.
I5.2.B Persistence & Crash Consistency is authorized, not accepted. D4, full D7
before PPW5, D8, Finished/Statistics consistency, Linux mDNS, migration and physical
durability remain open. Preserve owner work, historical evidence, 166 canonical
IDs, 292 immutable feedback records, NETWORK_UPDATES=false and all accepted
isolation, consent, recovery and I4/I5.1 contracts. No I5.2.C/PPW5 testing,
upstream merge/rebase, push, PR, deployment, packaging or release. Stop after B
for owner review.

## I5.2.A — Legacy and storage compatibility, owner review pending

C and whole-I5.1 acceptance were separately committed before implementation.
Specifications/evidence `247d50d613b25c33c4231c1922eab317a49a2579`.
Native source `e4a91d01` blocks malformed Book/Stats/Library/installed metadata
rewrite, cached non-object Settings overwrite and malformed Drawer editor writes;
fork app folders are excluded only at storage-root scans. No importer/schema or
new storage framework. [Matrix, formats, preservation, review and verification](<../Verso Reader Redesign/specs/storage-compatibility-a/README.md>).
Final workspace: 2084 pass/0 fail/7 ignored; compatibility 12/12 overlaps. fmt,
strict workspace Clippy, desktop/Kindle release and read-only ELF guard pass;
nine ARM warnings remain. Historical literals/synthetic failures and owner restart
are not device migration/power-loss proof. Owner work, 166 IDs, 292 immutable records,
NETWORK_UPDATES=false, isolation, Sync account/consent/default Off and all accepted
I4/I5.1 behavior remain. I5.2.A is **not accepted**. D4, full D7 before PPW5, D8,
Finished/Statistics replay and physical fsync/FAT/FUSE remain I5.2.B/physical gates.
Linux mDNS A–J remains unexecuted before I5.2.C acceptance/readiness decision.
No I5.2.B/C/PPW5 start, merge/rebase, push, PR, deployment, packaging or release.
Stop for owner review. Historical receipts remain intact.

## Whole I5.1 local owner acceptance — 17 December 2026

The owner separately accepts the entire I5.1 Cross-feature Integration phase, including accepted I5.1.A/B/C. I5.2.A Legacy & Storage Compatibility is authorized, not accepted.
This local acceptance supersedes historical pending wording only. Historical
evidence and unrelated owner changes remain intact. Linux mDNS A–J runtime,
PPW5 physical verification, deferred original-behavior restoration, persistence
and migration obligations remain open. Preserve 166 IDs, 292 immutable feedback
records, NETWORK_UPDATES=false, fork/KOReader and credential/SSH isolation, Sync
account/consent/default Off, B2 uncertainty and all accepted I4/I5.1 fixes.
D4/D7/D8 and Finished/Statistics reconciliation remain I5.2.B; D7 precedes PPW5.
No I5.2.B/C or PPW5 start, upstream merge/rebase, push, PR, deployment, packaging
or release. Stop after I5.2.A for owner review; do not mark I5.2.A accepted.

## I5.1.C local owner acceptance — 17 December 2026

The owner accepts I5.1.C at native `e37a3fcafbc356c824d00c2ea73e73951a29ff37` / specifications `c62f30f03e7cf39814e75f82a3885291bfa72b73`.
This local acceptance supersedes historical pending wording only. Historical
evidence and unrelated owner changes remain intact. Linux mDNS A–J runtime,
PPW5 physical verification, deferred original-behavior restoration, persistence
and migration obligations remain open. Preserve 166 IDs, 292 immutable feedback
records, NETWORK_UPDATES=false, fork/KOReader and credential/SSH isolation, Sync
account/consent/default Off, B2 uncertainty and all accepted I4/I5.1 fixes.
D4/D7/D8 and Finished/Statistics reconciliation remain I5.2.B; D7 precedes PPW5.
No I5.2.B/C or PPW5 start, upstream merge/rebase, push, PR, deployment, packaging
or release. Stop after I5.2.A for owner review; do not mark I5.2.A accepted.

## I5.1.C — Network & Services integration, owner review pending

B owner acceptance was separately recorded before C at native `05feb856` /
specifications `9cf0d54`, accepting `0a908269` / `886aa48`. Final Rust source is
`94b4e212a61ba2693dfeb953dc6158ae7fb88192`; specifications/evidence:
`c62f30f03e7cf39814e75f82a3885291bfa72b73`.
[Ownership matrix, source fixes, independent read-only review and verification](<../Verso Reader Redesign/specs/network-integration-c/README.md>)
record admitted-token fencing for Transfer body/API streams, discovery Stop
acknowledgement before explicit/replacement SSH listener admission, and idempotent
SSH cleanup before Wi-Fi Off even when the listener is known Off. Existing owners,
180s Automatic grace, 250ms mDNS fallback, port2222 and credential/key restrictions
remain. No new service/transport/manager/schema/persistent service state.

Final source:401 targeted and2076 workspace pass/0 fail/7 ignored (overlapping),
47 controlled browser scenarios,97+16 actual final-release Sync scenarios and
release Transfer/native Done pass. fmt, strict workspace Clippy, desktop/Kindle
release and read-only ELF pass; nine ARM warnings remain. Exact fingerprints and
initial failures are retained. Main caught the helper's stale-debug default,
excluded those runs and repeated actual runtime journeys with explicit release
binding. Raw command logs retain their original trailing blank lines.

Linux signal/watch/ownership fixtures and namespace runner are prepared but
**UNEXECUTED**, including Linux-only fixture typechecking; Darwin/ARM builds do
not verify Linux runtime. PPW5/live-provider/hardware remain unexecuted. Preserve
166 IDs,292 immutable records, NETWORK_UPDATES=false, fork/KOReader isolation,
Sync Off/account/consent, Transfer uncertainty, owner work and historical receipts.
I5.2.A–C, D4/D7/D8, Finished/Statistics reconciliation, dictionary physical fsync,
startup rotation, B3 restoration/full report parity and all inherited gates stay;
D7 before PPW5. **C and whole I5.1 are not accepted.** Stop for owner review.
No I5.2/PPW5 testing, upstream merge/rebase, push, PR, deployment, packaging or release.

## I5.1.B local owner acceptance — 17 December 2026

The owner accepts and freezes I5.1.B at native
`0a908269bb47483aa6299823f56ef50ddc7acb8d` / specifications
`886aa486d3a4521d2992ba6147dfa468a262a512`. This separate record supersedes
historical pending wording only; historical receipts retain their evidence limits.
I5.1.C Network & Services integration is authorized, not accepted. Preserve owner
changes, 166 canonical IDs, 292 immutable feedback records, NETWORK_UPDATES=false,
fork/KOReader isolation, credential/SSH restrictions, Sync default Off and account/
consent rules, Transfer publication uncertainty and all inherited gates. I5.2,
D4/D7/D8, Finished/Statistics reconciliation, physical fsync, live providers and
PPW5 remain open; D7 precedes PPW5 testing. No upstream merge/rebase, push, PR,
deployment, packaging or release. Stop after C for owner review; do not accept C.

## I5.1.B — Application integration, owner review pending

I5.1.A acceptance was separately recorded before B at native `197d45ba` /
specifications `d019a6a`. Final Rust source `3ac49f24` corrects paused Library
request admission, current Book Details identity/metadata and cache-only page
retention, cancelled Move persistence recovery, removed Reader save/Retry and
preserving external Finished reads. Existing owners/defaults/schema stay intact.
[Coverage matrix, concurrency assessment, native journeys/captures, review and
verification](<../Verso Reader Redesign/specs/application-integration-b/README.md>) distinguish 60 actual release-binary scenarios from
controlled owner fixtures. Final workspace: 2,072 pass / zero fail / seven ignored;
334 application / six focused tests overlap it. fmt, strict workspace Clippy,
desktop/Kindle release and read-only ELF guard pass; nine ARM warnings remain.
Specifications handoff: `886aa486d3a4521d2992ba6147dfa468a262a512`.
Five native captures include four controlled owner fixtures and one actual App
journey. Source review identifies an explicit I5.2 Finished/journal replay gap;
not every Statistics failure/restart case is closed. D4/D7/D8 and all inherited
compatibility/security/provider/device gates remain; D7 is mandatory before PPW5.
Exactly 166 IDs, 292 immutable records, NETWORK_UPDATES=false, fork/KOReader and
Sync identity/consent/default Off remain. Owner changes and historical receipts
are preserved. **I5.1.B is not accepted.** No I5.1.C/I5.2 start, upstream
merge/rebase, push, PR, deployment, packaging or release. Stop for owner review.

## I5.1.A local owner acceptance — 16 December 2026

The owner accepts and freezes I5.1.A at native
`e9715df331ec779e6d49e64b51dc52b8ed6ba1c7` / specifications
`fcf54f59d46a8b3e8fb0700d5443efe8d1413fa6`, including final tested Rust
`d6a4b933` and Finished scheduling correction `1bddfb03`. This separate record
supersedes historical pending wording only; historical receipts retain their
exact verification limits. I5.1.B Application Cross-feature Integration is now
authorized, not accepted. Preserve owner changes, 166 canonical IDs, 292 immutable
feedback records, accepted I4/I5.1.A behavior, NETWORK_UPDATES=false, fork/KOReader
isolation, Sync identity/consent/default Off and all credential/SSH restrictions.
D4/D7/D8 and broad persistence remain I5.2; D7 is mandatory before PPW5 testing.
I5.1.C Linux mDNS/network and all physical/provider/compatibility/security gates
remain open. No upstream merge/rebase, push, PR, deployment, packaging or release.
Commit B locally and stop for owner review; do not mark B accepted or begin C/I5.2.

## I5.1.A — Reader integration, owner review pending

D and whole-I4 local acceptance are separately recorded before I5 changes.
[Reader matrix, D6 adaptations, Finished timeout root cause, independent review,
verification and limits](<../Verso Reader Redesign/specs/reader-integration-a/README.md>) are the current handoff. I5.1.A is not accepted.
Preserve presented-page/FIFO/generation owners, 166 IDs, 292 immutable records,
NETWORK_UPDATES=false, fork isolation and all inherited gates. D4/D7/D8 remain
I5.2; D7 before PPW5. I5.1.B/C and I5.2 are not started. No upstream merge/rebase,
push, PR, deployment, packaging or release. Stop for owner review.

## Whole I4 local owner acceptance — 16 December 2026

The owner accepts the entire I4 implementation phase, including separately accepted I4.10.D (`051906a5` / `1b9b2da`). Historical pending wording is superseded only as to local acceptance. I5.1.A Reader integration is authorized, not accepted. Preserve 166 canonical IDs, 292 immutable feedback records, NETWORK_UPDATES=false, fork/KOReader isolation, credential/SSH restrictions, Sync identity/consent/default Off, report/history policy, B2 uncertainty and U3.1.A. Inherited failures and all physical gates remain open. I5.1.B/C and I5.2 are not authorized; D7 remains high priority before PPW5. No merge/rebase, push, PR, deployment, packaging or release. Stop for owner review after I5.1.A.

## I4.10.D local owner acceptance — 16 December 2026

The owner accepts I4.10.D at native `051906a5` / specifications `1b9b2da`. This separate acceptance supersedes historical pending wording only. Inherited failures, deferred parity, hardware gates and physical verification remain open. Whole-I4 acceptance is recorded separately before I5 changes.

## I4.10.D — local corrections, owner review pending

C acceptance was separately recorded before D at native `835bd46f` / specs
`cb695da`, accepting `57896ca0` / `8b1c1dc`. D selectively corrects mDNS
signal/watcher/shared ownership, wake battery rereads, padded framebuffer byte
counting, L07 durable crash notice and source-independent local rollback.
[Matrix, source/review/evidence, legacy assertions and retained gates](<../Verso Reader Redesign/specs/system-lifecycle-d/README.md>).
D and the whole I4 phase are not accepted. Linux responder runtime, startup
rotation, physical Wi-Fi/SSH/USB/sleep, I5/PPW5/live-provider and all inherited
B3/U3/storage/update gates remain open. Preserve166 IDs,292 immutable records,
NETWORK_UPDATES=false, Sync default Off, fork isolation and owner work. No I5,
PPW5 testing, merge/rebase, push, PR, deployment, packaging or release. Stop for
owner review. Historical acceptance/evidence scopes below remain distinct.

## I4.10.C local owner acceptance — 16 December 2026

The owner accepts I4.10.C at native `57896ca0` / specifications `8b1c1dc`.
This separate acceptance precedes D changes and supersedes historical pending
wording only; C receipts retain their exact source, synthetic and physical limits.
I4.10.D System Lifecycle & Support is authorized, not accepted. Preserve owner
modifications, 166 canonical IDs, 292 immutable feedback records, NETWORK_UPDATES=false,
fork/KOReader isolation, Sync available/default Off, account/consent rules and all
retained B3/U3/I5/PPW5/live-provider/ARM-warning gates. No I5 or PPW5 testing,
upstream merge/rebase, push, PR, deployment, packaging or release. Stop after D
for owner review; neither D nor the whole I4 phase is accepted.

## I4.10.C — bounded implementation, owner review pending

B4 and whole-B acceptance were separately recorded before C at native
`8954fb33` / `ad79aaf4`, specifications `d6fb2a9` / `4f8dcde`.
[C capability matrix, implemented scope, upstream reconciliation and evidence](<../Verso Reader Redesign/specs/downloads-updates-c/README.md>) distinguish disabled
shipping capabilities from synthetic worker/launcher verification. C preserves
NETWORK_UPDATES=false, fork identity, accepted B1–B4/U3.1.A, 166 IDs and all
292 immutable feedback records. Existing records and prior staged/trial/recovery
work stay owned; cleanup uncertainty is explicit. No offline ZIP, KPM repository,
OPDS/Calibre or new installation/signing/transport path is introduced.
C is not accepted. Deferred B3 restoration/full report-content parity, D4/D6/D8,
D7 before PPW5, D3 physical fsync, I5 migration/reliability, D/mDNS/L07, PPW5-first
acceptance and nine ARM warnings remain. Do not start D/I5 or enable distribution.
No merge/rebase, push, PR, deployment, packaging or release. Stop for owner review.

## Whole I4.10.B local owner acceptance — 16 December 2026

The owner accepts and freezes all of I4.10.B, including accepted B1–B4, at native
`a398cc71` / specifications `a84288e`. B4 acceptance is separately committed.
Historical pending statements are superseded only as to local acceptance; all
receipts retain their evidence limits. I4.10.C Downloads, Updates & Rollback is
authorized, not accepted. Preserve NETWORK_UPDATES=false, fork installation/storage
identity, U3.1.A, 166 IDs, 292 immutable records and owner work. Deferred B3
credential/SSH restoration, full report-content parity, U3 D4/D6/D8, D7 before
PPW5, D3 physical fsync, I5 migration/reliability, PPW5-first acceptance and nine
ARM warnings remain. I4.10.D/mDNS/L07 and I5 are not started. No upstream merge,
rebase, push, PR, deployment, packaging or release. Stop after C for owner review.

## I4.10.B4 local owner acceptance — 16 December 2026

The owner accepts B4 at native `a398cc71` / specifications `a84288e`.
This separate record supersedes historical pending wording only. Existing source,
fixture, privacy, provider, filesystem and physical-evidence limits remain.
Full report-content parity, outside-fork discovery and deferred B3 credential/SSH
restoration remain obligations. This acceptance does not broaden disclosure or
confer device or release acceptance. Preserve all accepted B1–B4/U3.1.A behavior,
166 canonical IDs, 292 immutable feedback records, NETWORK_UPDATES=false and fork
isolation. Whole-B acceptance is recorded separately before C implementation.
No push, PR, deployment, packaging or release.

## I4.10.B4 — Reports & final Transfer integration, owner review pending

B3 is owner-accepted at `932197cf` / `276469b`, separately recorded before B4
at `61b4f8fa` / `c23203d`. [B4 parity, privacy, recovery and verification](<../Verso Reader Redesign/specs/file-transfer-b4/README.md>)
records narrow diagnostic-event report copies through Files, immutable history,
auth/Stop/scratch ownership and persistent recovery for the existing upload pause.
Full original/legacy diagnostic-content parity and outside-fork discovery remain
explicit; no raw-log, SSH or credential access is broadened. B3 restrictions stay
post-PPW5. Exactly 166 IDs, 292 immutable records, NETWORK_UPDATES=false, accepted
B1/B2/B3/U3.1.A/I4.9, account/consent and fork/KOReader isolation remain.
Keep D7 before PPW5 testing, D3 physical fsync, I5.2.A/D4/D6/D8, I4.10.C/D/mDNS/L07,
nine ARM warnings, PPW5/live-provider and all existing physical gates.
B4 and whole I4.10.B are not accepted. No C/D start, push, PR, deployment,
packaging or release. Stop for owner review. Historical receipt limits remain.

## I4.10.B3 local owner acceptance — 16 December 2026

The owner accepts and freezes B3 at native `932197cf` / specifications `276469b`.
This separate acceptance supersedes historical pending wording only; source,
fixture, provider, filesystem and physical-evidence limits remain unchanged.
I4.10.B4 Reports & Final File Transfer Integration is authorized, not accepted.
Preserve accepted B1/B2/B3/U3.1.A, 166 canonical IDs, 292 immutable feedback
records, NETWORK_UPDATES=false and fork/KOReader isolation. Credential/SSH
restoration remains after PPW5 owner acceptance; B4 does not depend on it.
D7 stays prioritized before PPW5 testing, D3 directory fsync remains a physical
gate, D4/D6/D8 remain I5, and mDNS lifecycle correction stays I4.10.D.
Do not begin I4.10.C/D, push, PR, deploy, package or release. Stop after B4
for owner review; neither B4 nor whole I4.10.B is accepted.

## I4.10.B3 — compatibility audit, owner review pending

U3.1.A is owner-accepted at native `1d2c0ca9` / specifications `8b0784a`,
separately recorded before B3 at `49979d12` / `0567590`.
[Original/current/upstream capability matrix, durable parity ledger, dependency
classification and concrete B4 handoff](<../Verso Reader Redesign/specs/credentials-ssh-b3/README.md>) retain original browser credential
entry and explicit SSH public-key provisioning as post-PPW5 restoration obligations.
No restriction met the threshold for immediate restoration; no production change.
The mDNS signal/stale-watcher/shared-responder gaps remain assigned to I4.10.D;
they are not fixed by this audit. B3 is not accepted; B4/C/D are not implemented.
Preserve 166 IDs, 292 immutable records, NETWORK_UPDATES=false, B1/B2/U3/I4.9,
fork/KOReader isolation, all I5 and physical/provider/filesystem gates. D7 remains
prioritized before PPW5 owner testing. No push, PR, deployment, packaging or release.
Stop for owner review. Historical pending statements below retain their evidence
scope and are superseded only where acceptance was separately recorded.

## U3.1.A local owner acceptance — 16 December 2026

The owner accepts U3.1.A at native `1d2c0ca9` / specifications `8b0784a`.
This separate acceptance supersedes historical pending wording only; all source,
fixture, provider, filesystem and physical-verification limits remain.
I4.10.B3 credentials/SSH compatibility audit and confirmed necessary corrections
are authorized; B3 is not accepted. Preserve B1/B2/I4.9, 166 IDs, 292 immutable
feedback records, NETWORK_UPDATES=false and fork isolation. D4/D6/D8 remain I5;
D7 is prioritized before PPW5 owner testing; D3 directory fsync needs actual PPW5
filesystem validation. No B4/C/D implementation, push, PR, deployment, packaging
or release. Stop after B3 for owner review.

## U3 checkpoint decisions — 16 December 2026

The owner accepts B2/R01 at native `5e8edd49` / specifications `bc1eaa5`.
This supersedes historical B2 acceptance-pending prose only; evidence limits remain.
The owner approves U3.0 selective integration (audit `cea4fea`, branch
`audit/u3-upstream-delta`), not a merge of upstream v0.6.0 `a5980758`.
U3.1.A authorizes only D1/D2/D3/D5 adaptations and focused verification.
Preserve 166 IDs, 292 immutable feedback records, all B1/B2/I4.9 contracts,
NETWORK_UPDATES=false and isolation. D7 remains prioritized before PPW5 owner
testing for potential reading-position loss; D4/D6/D8 retain I5 owners.
Stop for owner review; U3.1.A is not accepted. No B3/B4/C/D, push, PR,
deployment, packaging or release.

## I4.10.B2-R01 — feedback refinement, owner review pending

[B2-R01 feedback and focused evidence](<../Verso Reader Redesign/specs/file-transfer-b2.md#i410b2-r01--web-transfer-feedback-refinement>)
uses published filename/authorized relative folder without absolute paths in ordinary
uncertainty feedback, and keeps current export results without obsolete success or
loss of unresolved partial warnings. Existing HTTP outcomes, session latch, recovery,
B1 and all safeguards remain. B2/R01 are not owner-accepted. Preserve166 IDs,
292 immutable records, NETWORK_UPDATES=false, isolation and all I5/PPW5-first gates.
B3 credentials/SSH and B4 reports remain untouched. No push, PR, deployment,
packaging or release. Stop for owner review.

## I4.10.B2 — Web App & File Operations, owner review pending

B1/R01 acceptance is separately recorded at native `cd1d1f12` / specifications
`f0ad090`, accepting `ad0806f8` / `ae6d2b7`. [B2 parity and evidence](<../Verso Reader Redesign/specs/file-transfer-b2.md>)
records the six Web references through original HTTP/API/resource owners, truthful
published-uncertain upload recovery/retry, partial export and canonical-temp deep-tree
fixture correction. Native B1 pairing/Activity/Done/Stop/Restart/cleanup remain.
Preserve166 IDs,292 immutable records, NETWORK_UPDATES=false, isolation, accepted
I4.9/I4.F, all I5 and PPW5-first gates. B2 is not owner-accepted. B3 credentials/SSH
and B4 reports/housekeeping remain unstarted. No push, PR, deployment, packaging or
release. Stop for B2 owner review.

## I4.10.B1/R01 local owner acceptance — 16 December 2026

The owner accepts B1/R01 at native **`ad0806f8`** and specifications
**`ae6d2b7`**, against original Verso **`141e247a`**. This separate record
supersedes historical review-pending wording only; prior receipts retain their
source, fixture, runtime and physical-verification limits.

B2 Web App & File Operations is now authorized, not owner-accepted. Preserve
B1 native pairing, Activity, Done/Stop/Restart and cleanup, 166 canonical IDs,
292 immutable feedback records, accepted I4.9/I4.F safeguards,
NETWORK_UPDATES=false, fork/KOReader isolation, all I5 investigations and
PPW5-first gates. B3 credentials/SSH and B4 reports/housekeeping remain assigned
and unstarted. Stop after B2 for owner review. No push, PR, deployment,
packaging or release.

## I4.10.B1-R01 — focused refinement, owner review pending

[Measured native Transfer refinement](<../Verso Reader Redesign/specs/file-transfer-b1.md#i410b1-r01--focused-refinement>) adopts owner-approved landscape
density/bottom pagination, centered measured failure groups and deadline-based
inactivity footer eligibility. Original HTTP/auth/API/session/event owners and
shared Decisions remain. B1/R01 are not accepted. Preserve166 IDs,292 audit
records, all accepted I4.9/I4.F behavior and every inherited gate. Deep-tree host
fixture investigation remains B2; no weakened test or B2 implementation. No push,
deployment, packaging or release. Stop for owner review.

## I4.10.B owner scope revision and B1 — owner review pending

The owner prioritizes original HTTP/browser workflows and UI/UX. Prior tunnel/TLS,
separate security modes and new auth/crypto proposals are withdrawn. Accepted I4.9
protections remain; credential/SSH conflicts stay explicit for focused B3 review.
[B1 native Transfer receipt](<../Verso Reader Redesign/specs/file-transfer-b1.md>) records frozen77A–C adoption through existing
Session/Server/Auth/Keeper owners and shared feedback/pagination. No B2/B3/B4,
canonical design changes, push, deployment, packaging or release. Stop for review.
Preserve166 IDs,292 immutable feedback records, accepted I4.9/I4.F, Sync available
and default Off, NETWORK_UPDATES=false, fork/KOReader isolation, I5.2.A, C/D/L07,
all I5 investigations, nine inherited ARM warnings and PPW5-first physical gates.

## I4.10.B Phase 0 — targeted plan, owner review pending

I4.F-C/R01 is locally accepted at `c5983cbf` / `e938847`, separately recorded in
native `ae8620e2` / specifications `0757492`; whole-I4.F freeze is separately
recorded in `711bd497` / `e31dc55`. Historical pending prose/receipt flags below
retain their original evidence scope and are superseded only as to acceptance.

[The targeted File Transfer/Web App plan](<../Verso Reader Redesign/specs/file-transfer-webapp-plan.md>) compares original routes, accepted
source and frozen designs; records confirmed gaps/error paths; proposes transport,
explicit SSH public-key trust, report retrieval and four bounded implementation
batches with final integration. SSH tunnel is a conditional recommendation, not an
approved desktop/mobile workflow replacement. Stop for owner review before implementation.

Exactly **166** IDs and all **292** immutable feedback records/final dispositions remain;
Transfer/report future records are not resolved. Accepted I4.9/I4.F, production Sync
available/default Off, NETWORK_UPDATES=false, fork/KOReader isolation, I5.2.A,
I4.10.C/D/L07, all I5 investigations, nine ARM warnings and PPW5-first physical
gates remain. Documentation/source review only; no production/canonical design
source change, broad tests/builds, device access, adaptive/UI-font-size work,
push, PR, deployment, packaging or release.

## Whole I4.F local freeze — 16 December 2026

The owner accepts and freezes the complete I4.F A/B/C milestone, including its
accepted refinements. C acceptance is separately committed at native **`ae8620e2`** /
specifications **`0757492`**, accepting **`c5983cbf` / `e938847`**. Historical pending
statements below retain their checkpoint scope and are superseded only as to local
acceptance. All 292 immutable feedback records and final dispositions, exactly
166 canonical IDs, accepted 18.1–18.6 contracts and all inherited gates remain.

I4.10.B **Phase 0 targeted planning only** is now authorized; stop for owner review
before implementation. Preserve accepted I4.9 behavior; production Sync available,
default Off; NETWORK_UPDATES=false; development fork and KOReader isolation;
I5.2.A storage-discovery parity; I4.10.C update/download/rollback and I4.10.D
lifecycle/L07; all I5 investigations; nine inherited ARM warnings; PPW5-first
physical gates. No adaptive UI or system/UI font-size work. No production source
or canonical design source changes, push, PR, deployment, packaging or release.
This freeze does not confer physical, live-provider or release acceptance.

## I4.F-C local owner acceptance — 16 December 2026

The owner accepts and freezes I4.F-C, including R01, at native **`c5983cbf`** /
specifications and evidence **`e938847`**, against original **`141e247a`**.
This separate acceptance supersedes historical C review-pending wording only;
existing receipts retain their exact source, fixture and runtime scope. Acceptance
is local implementation acceptance, not physical, live-provider or release acceptance.
The immutable 292 records retain their final dispositions, including 15 future
assignments and seven verification limitations; exactly 166 canonical IDs remain.
All accepted I4.9/A/B behavior and existing security, isolation, storage, I4.10/I5,
nine ARM warning and PPW5-first physical gates remain. No production or canonical
design change, push, PR, deployment, packaging or release.

## I4.F-C-R01 — owner review pending

[Focused visual refinement](<../Verso Reader Redesign/specs/feedback-implementation-c.md>) top-aligns measured Decision text and
uses the shared Recovery alert heading for render failure. Setup, Sync R02 and
Library 61D/61E stay approved and unchanged. All 292 records, 166 IDs, 15 future
assignments, seven limitations and every existing gate remain. No I4.10.B, push,
deployment, packaging or release. Stop for final owner review.

## I4.F-C — local implementation, owner review pending

B acceptance is separately recorded at native `a6adb889` / specifications
`0c059de`. [C implementation and final reconciliation](<../Verso Reader Redesign/specs/feedback-implementation-c.md>)
records shared measured decisions, owner-local contextual feedback and approved
Setup docked Recovery. The 292-record index is unchanged: A24 (including three
accepted supersessions), B125, C18, already compliant15, intentional75, gated13,
future15 and verification limitations7; zero confirmed unresolved I4.F defects.
Exactly166 IDs and every prior gate remain. C/I4.F are not owner-accepted;
no I4.10.B, push, PR, deployment, packaging or release. Stop for owner review.

## I4.F-B local owner acceptance — 15 December 2026

The owner accepts and freezes I4.F-B at native `06020bb0` / specifications
`f14255f`, including R01 and the processing geometry correction. This separate
acceptance supersedes historical B review-pending prose only; existing receipts
retain their exact evidence scope. I4.F-C is authorized, not owner-accepted;
the entire I4.F remains unaccepted. Preserve the immutable 292-record audit,
166 canonical IDs, accepted A/B and I4.9/I4.10.A behavior, all I4.10.B/C/D and I5
requirements, NETWORK_UPDATES=false, Sync default Off, fork/KOReader isolation,
nine ARM warnings and PPW5-first physical gates. No push, PR, deployment,
packaging or release. Stop after C for owner review.

## B processing geometry — owner review pending

[Focused correction](<../Verso Reader Redesign/specs/feedback-processing-geometry.md>) contains the complete 20px bar visual
inside the viewport without changing Reader allocation. The historical 0% was
fixture default data; production stale-layout suppression is retained. All gates
and 292 records/166 IDs remain. No C, push or release. Stop for owner review.

## I4.F-B-R01 — owner review pending

[Notice relevance and deduplication](<../Verso Reader Redesign/specs/feedback-implementation-b-r01.md>) resolves D1/D2/D3 and the
35 dependent B records against production `c181714f`, B evidence `4b13d32`
and reconciliation `885a8556` / `166b71e`. Contextual instructions bind to the
actual originating instance and relevant state; ordinary cross-screen receipts
and accepted A terminal-result/recovery semantics remain distinct. Effective B
consumer closures: 125; eight C, eight I4.10, FB-A-023 and verification gaps stay
assigned. The immutable 292-record baseline, 166 IDs and every gate remain.
No C implementation, push, PR, deployment, packaging or release. R01/B/I4.F are
not owner-accepted. Stop for owner review. Earlier checkpoints below retain
their dated scope; the linked R01 receipt is current.

## I4.F-B closure reconciliation — owner review pending

Baseline native `c181714f` / specifications `4b13d32`; documentation only.
[Reconciled 123 partial records](<../Verso Reader Redesign/specs/feedback-closure-reconciliation-b.md>): 69 verified consumer semantics
(including three accepted A supersessions), 35 dependencies on three actual B
defects, eight C, eight I4.10 and three verification-only gaps. Existing shared
and representative owner evidence is sufficient for equivalent consumers;
renderer changes alone do not close semantics. Deferred contextual notice
relevance, duplicate Text Files validation and visible provider-save feedback
remain B defects. Original 292 records, 166 IDs and every existing gate remain.
No new builds/tests or production changes; no C start, push, PR or release.
B/I4.F remain unaccepted. Stop for owner review. Historical checkpoint counts
below retain their original scope; the linked supplement is current.

## I4.F-B — local transient/processing checkpoint, owner review pending

Accepted A/R01 is separately recorded at native `068b577c` / specs `c7accf2`.
B migrates the existing notice renderer and operation-owned static processing;
[verification, evidence, dispositions and limits](<../Verso Reader Redesign/specs/feedback-implementation-b.md>).
The immutable 292-record audit and 166 IDs remain. 24 B records are fully resolved;
consumer-specific gaps remain explicit, not automatically closed by shared styling.
I4.F-B/I4.F are not owner-accepted. No C/I4.10.B, push, PR, deployment, packaging
or release. Preserve all accepted behavior, isolation, NETWORK_UPDATES=false,
I5.2.A storage parity, I5/I4.10 blockers, nine ARM warnings and PPW5-first gates.

## I4.F-A/R01 local owner acceptance — 15 December 2026

The owner accepts and freezes I4.F-A including R01 at native `0a4ef19e` /
specifications `1bdc988`, against original `141e247a` and audit `961bf54c` /
`c65a7d2`. This supersedes historical A review-pending prose only. Existing
A/R01 receipts retain their original verification scope; no new physical or
release acceptance is claimed. I4.F-B (RC-01/02) is now authorized, not accepted.
Preserve 292 immutable audit records, 166 canonical IDs, accepted I4.9/I4.10.A,
NETWORK_UPDATES=false, fork/KOReader isolation, I5.2.A discovery parity, all
I4.10.B/C/D and I5 blockers, nine ARM warnings and PPW5-first physical gates.
No I4.F-C, push, PR, deployment, packaging or release. Stop for B owner review.

## I4.F-A-R01 — minor refinement, owner review pending

Suppress same-owner Settings status drawing only while Recovery is active, retaining
its allocation/draft/keyboard. Restore status after Keep here. Connectivity copy
preserves cause-specific correction and exact failure ownership; Connections uses
the existing corrective Settings route.18.5 prefers visible bar, sufficient existing
margin, then approved22px corner fallback; no viewport/reflow change.
See the current [R01 receipt](<../Verso Reader Redesign/specs/feedback-implementation-a.md>).
No B/C/I4.10.B, push or release. All prior gates remain; R01 is not owner-accepted.

## I4.F-A — recovery and priority implementation, owner review pending

Owner authorizes RC-03/04/08 after the completed Phase1 audit. Existing Reader,
Notes, Settings, Books and DrawerWorker retain exact failure/retry ownership;
App and local hosts give recovery draw/input priority without discarding
independent results. [Ledger, verification and review](<../Verso Reader Redesign/specs/feedback-implementation-a.md>)
retain the original292-record baseline and21 resolved A dispositions.

The owner explicitly permits a22px corner overlay when native margins are too
small, even if it covers content; full44px hit, viewport/reflow/bars unchanged.
Setup alternative C (visible inert Setup under shared docked Recovery, bottom
actions) is approved for **I4.F-C**, documentation only in A. The accepted durable
Setup barrier is unchanged. No global notice/processing/decision migration or
I4.F-B/C / I4.10.B implementation occurred.

**I4.F-A and I4.F are not owner-accepted.** Exactly166 canonical IDs, accepted
I4.9/A, NETWORK_UPDATES=false, fork and KOReader isolation, I5.2.A original storage
discovery parity, I4.10.B/C/D blockers, all I5 investigations, nine inherited ARM
warnings and PPW5-first physical gates remain. No push, PR, deployment, packaging
or release. Stop for owner review. Historical review-pending/status prose below
retains its original checkpoint scope; the linked receipt is current.

## I4.F Phase 1 — audit complete, owner review pending

Separate I4.10.A/R01 local acceptance commits are native **`62d57ccf`** /
specifications **`aa8640c`**, accepting `8c233e62` / evidence `667c861`.
The [authoritative feedback audit](<../Verso Reader Redesign/specs/feedback-audit.md>)
compares original `141e247a` with current native source: **292 counted records**,
47 MIGRATED, 139 LEGACY, 29 INCORRECT, 17 MISSING, 43 INTENTIONAL EXCEPTION,
13 NOT REACHABLE and four UNVERIFIED. Source-scoped inventories retain individual
triggers, owners, original/current references, consequences and verification.

Only audit documentation changes. Setup's full-surface18.4 is permitted;
tighter content/action grouping remains a proposal, preserving Back/Retry and
the accepted durable barrier. No production/canonical changes, builds, tests,
new captures, device/KOReader input access or future implementation occurred.
Exactly166 IDs, accepted I4.9/A, `NETWORK_UPDATES=false`, fork isolation, I5.2.A
storage discovery parity, I4.10.B/C/D blockers, all I5 investigations, nine ARM
warnings and PPW5-first physical gates remain. UI font-size customization and
adaptive implementation remain outside scope. **I4.F is not accepted.** Stop
for owner review before implementation. No B start, push, PR, deployment,
packaging or release.

## I4.10.A local owner acceptance — 15 December 2026

The owner explicitly accepts I4.10.A, including R01, at native **`8c233e62`**
and specifications/evidence **`667c861`**, against original Verso **`141e247a`**.
This separate acceptance supersedes historical A review-pending statements only.
Existing verification receipts keep their original source, runtime and fixture
scope; no new build, test, live-provider or physical-device acceptance is claimed.

I4.F Phase 1 is authorized as a read-only source/design audit before I4.10.B.
Setup recovery presentation remains within that audit; preserve the accepted
durable completion barrier and Back to setup / Retry saving behavior.
Exactly **166 canonical IDs**, accepted I4.9, `NETWORK_UPDATES=false`, development
fork isolation, I5.2.A full storage discovery parity, isolated KOReader inputs,
I4.10.B/C/D release blockers, all I5 investigations, nine inherited ARM warnings
and all PPW5-first physical gates remain. System/UI font size customization and
adaptive implementation remain outside this scope. I4.F is **not accepted**.
No production/canonical source changes, future batch implementation, push, PR,
deployment, packaging or release are authorized by this audit.

## I4.10.A-R01 — focused refinement, owner review pending

Ready guidance follows the accepted production top/bottom-center tap contract.
Completion failure uses full-surface 18.4 Recovery with explicit Back / Retry;
the durable save barrier remains. KOReader retains its approved two-column
landscape composition with measured column widths and truthful annotation wording.
[Focused changes, before/after evidence, storage differences and limits](<../Verso Reader Redesign/specs/setup-onboarding.md#i410ar01--focused-refinement-owner-review-pending>).
Fresh R01: 22 focused tests and 11 final-binary scenarios pass; Clippy/fmt,
desktop/Kindle and ELF pass. A workspace evidence is reused, not rerun.
Storage compatibility / proposed safe access policy belong to **I5.2.A**, using
synthetic fixtures; full original discovery parity remains a release requirement.
**I4.F — Reusable Feedback System Audit** is scheduled after A acceptance and
before I4.10.B; all native feedback call sites / patterns 18.1–18.6, not started.
Exactly **166 IDs**; A is **not owner-accepted**. NETWORK_UPDATES=false, all I5
(including Finished readiness and moving.rs:1061 AlreadyExists), security/physical
gates and nine ARM warnings remain. No I4.10.B, push, deployment, package or release.

## I4.10.A Setup & Onboarding — local implementation, owner review pending

I4.9.D and all I4.9 are locally accepted/frozen in separate native `3f6ea8e3` /
specifications `f645cb4` commits, against D `cbfcb0d3` / `c6fbbfe`.
I4.10.A reuses Setup/FolderChoice/Store/KOReader and shared native UI, adds the
approved durable completion Retry gate and retains unavailable-root selections.
[Behavior, source comparison, evidence, inherited discovery decision and limits](<../Verso Reader Redesign/specs/setup-onboarding.md>).
Fresh verification: **1,993 workspace pass / zero fail / six ignored**, strict
Clippy/fmt, desktop/Kindle release and ELF guard pass; **34 final-desktop-binary
scenarios** and two actual-font PPW5 sheets. The same-source Finished test failed
in a full run and alone before the passing full rerun; I5 remains open.
Exactly **166 IDs**; **I4.10.A is not owner-accepted**. Earlier pending D records
are historical and superseded only as to local acceptance. All I4.10.B/C/D, I5,
physical gates and nine ARM warnings remain; Sync default Off and NETWORK_UPDATES=false.
No push, PR, deployment, package or release. Stop for owner review.

## I4.9.D local owner acceptance and I4.9 milestone freeze — 15 December 2026

The owner accepts I4.9.D at native **`cbfcb0d3`** / specifications and evidence
**`c6fbbfe`**, against original Verso **`141e247a`**, and freezes all of I4.9
(A/B/C/D). This is scoped local acceptance, not full live-provider, physical-device
or release acceptance. This supersedes historical D review-pending statements;
existing receipts retain their exact verification scope and limitations.

I4.10.A Setup & Onboarding is authorized and is **not owner-accepted**.
Preserve exactly 166 canonical IDs, accepted I4.9 behavior, production Sync default
Off, `NETWORK_UPDATES=false`, I4.10.B/C/D, all I5 investigations, nine inherited ARM
warnings and physical acceptance gates. Roadmap: I4 → I5 → I6.1 PPW5 physical /
refinement → I6.2 adaptive expansion → I6.3 final device regression → I7.
No push, PR, deployment, package or release. Stop for I4.10.A owner review.

## I4.9.D local compatibility checkpoint — owner review pending

I4.9.C is accepted and frozen at native `7966543b` / specifications `13fb789`;
separate local acceptance commits are native **`1958c34e`** / specs **`d91d0ad`**.
This supersedes historical C pending status only; no live/device/release acceptance.
D found no confirmed integration regression and changes no production code.
[Provider matrix, source comparison, fresh/reused evidence and live limitations](<../Verso Reader Redesign/specs/online-services-compatibility.md>).
Fresh online 31/0, dictionary 35/0, translation Settings 3/0 and Sync Settings 9/0
have overlapping filters. Host Wikipedia/Google probes succeeded; KOReader timed
out; authenticated DeepL/KOReader/BookOrbit/custom environments remain unverified.
Exactly 166 IDs, accepted A/B/C, Sync default Off/Drawer, NETWORK_UPDATES=false,
all I4.10/I5/physical gates and nine ARM warnings remain. Roadmap remains
I4 → I5 → I6.1 PPW5 physical/refinement → I6.2 adaptive expansion → I6.3 final
regression → I7; system/UI font customization stays outside this release.
D is **not owner-accepted**. No I4.10 implementation, push, PR, deployment,
package or release. Stop for owner review.

## I4.9.C local owner acceptance — 15 December 2026

The owner accepts and freezes I4.9.C at native **`7966543b`** and
specifications/evidence **`13fb789`**, against original **`141e247a`**.
This is local implementation acceptance only, not live-provider, physical-device
or release acceptance. It supersedes earlier C review-pending status; historical
receipts retain their exact baseline and verification scope.

I4.9.D Online Services Compatibility Verification is authorized and is **not
owner-accepted**. Preserve accepted A/B/C, production Progress Sync default Off,
Drawer Sync, redirect trust, explicit conflict resolution, `NETWORK_UPDATES=false`
and exactly **166 canonical IDs**. I4.10 remains with its assigned owner; all
release blockers, I5 investigations, nine inherited ARM warnings and physical
gates remain open. Roadmap: I4 → I5 → I6.1 PPW5 physical/refinement → I6.2
adaptive expansion → I6.3 final device regression → I7. System/UI font size
customization is outside this release. No push, PR, deployment, package or release.

## Final Drawer Sync parity and I4.9.D scope amendment

Source comparison at original141e247a / R02abfc64fe confirms an obsolete
production integration gate, not a fixture capability state: the restored
Service was available, but Drawer draw hardcoded Unavailable, input discarded
Sync, and App's request entry had been removed. Original Drawer dispatched
`Ask::SyncNow`; approved S01/S02/S05 and accepted I4.8.C R03 retain that action.

Restore the incumbent Drawer event → App → `Service::ask(Asker::Drawer,
Ask::SyncNow)`. Settings uses the same request admission, authorization,
deduplication, pending/consent and network owner. The shared R02 conflict sheet
handles eligible current-book conflicts. No automatic overwrite, credential,
history or account bypass is added. Off hides Sync while preserving its saved
slot/order; On exposes the action. Incomplete login provides Setup guidance
without a request. Manual and Automatic both allow explicit Sync now; running
requests show pending and suppress repeat taps. Authentication/network/cancelled
results come from the Service; new explicit demand remains usable. No default,
capacity, ordering, geometry or canonical inventory changes; exactly166IDs.

### Focused verification receipt

Drawer tests **82/0**, affected Sync/Reader tests **102/0** (filters may overlap);
strict workspace Clippy/fmt, desktop and Kindle release build, read-only ELF guard
pass. No broad workspace test rerun. Actual shipping binary fixtures exercise
Drawer Sync → existing R02 Cancel/Send, changed remote rejection, upload failure
and retained pending after restart. Compact native Drawer screenshot and exact
commands/source/binary hashes live in `artifacts/drawer-sync/verification.json`.
R01/R02 unchanged security/consent/isolation/protocol evidence is reused; nine
ARM warnings and all prior intermittent I5 investigations remain open.

### I4.9.D — Online Services Compatibility Verification

This is the owner's current D scope, superseding earlier broader D wording.
Reuse original Verso provider integrations and protocol behavior wherever
possible; retain accepted A/B/C improvements. No provider architecture rewrite,
provider-specific feature or service optimization without demonstrated need.
Correct only confirmed integration regressions or material correctness/security
issues. Use available authorized test environments. Do not require purchased API
keys or new provider accounts. Record unverified live-provider compatibility
truthfully. This amendment authorizes no D implementation.

Preserve NETWORK_UPDATES=false, PPW5-first I6.1→I6.2→I6.3 roadmap, all assigned
I4.10/I5/I6 gates and nine ARM warning investigations. Prior R02 Unavailable
receipts remain historical facts for their exact baseline. C is not
owner-accepted. No push, PR, deployment, package or release.

## I4.9.C-R02 — explicit local-position resolution, owner review pending

The owner approves a narrowly scoped manual conflict confirmation. Stay remains
session-only and authorizes no replacement; automatic sending still protects
unresolved remote data. Sync now for the open book can show **Sync current
position?**, **This device / Server**, replacement disclosure and **Cancel / Send**
on the incumbent measured, paginated confirmation sheet. No third offer action,
new Settings screen, canonical frame or general overwrite permission is added.

Send consumes an ephemeral account/profile/authorization, book/open-generation,
local-position and exact-remote-version decision. A required durable checkpoint
precedes transport. The worker revalidates the local candidate and authorization,
GETs the remote immediately before PUT and stops if the exact version changed.
The incumbent transport guard rechecks the consumed book/local decision at every
HTTP hop, together with existing profile/auth/radio checks. Only the reviewed
book is sent; unrelated pending work receives no permission.
Cancel, stale decisions and failed uploads retain pending work; restart retains
work but no overwrite decision. Successful upload uses existing exact-version
acknowledgement and durable state ownership. Protocol has no atomic server CAS:
the GET–PUT window still permits a concurrent server race.

The comparison reuses incumbent Reader page references and located percentages,
bound to the presented local anchor and exact remote fingerprint/open generation.
Without a resolved reference, it uses actual local or labelled server-reported
percentage; unavailable references stay unavailable, never guessed page numbers. The shared sheet wraps and
paginates identity/destination text using the selected Inter/Literata metrics.
R01 Go/Retry/Return evidence remains applicable; focused R02 evidence is separate
under `artifacts/i49cr02`. C remains **not owner-accepted**. Production Sync stays
available, default Off. Redirect/credential protections, NETWORK_UPDATES=false,
I4.9.D, I4.10, all I5/I6 gates and nine ARM warnings remain. No push, PR,
deployment, packaging, release, D or adaptive implementation.

## Owner roadmap amendment — I4.9.C-R02, 15 December 2026

This amendment supersedes the earlier pre-device I4.11 sequence, including
historical handoffs below. Paperwhite 5 (PPW5) is the primary reference device.

| Milestone | Current sequence and acceptance boundary |
| --- | --- |
| I4 | Complete I4.9.C/D, then I4.10.A–D. Existing release blockers remain. |
| I5 | Integration/performance; compatibility, persistence/recovery; security and functional parity. All existing investigations stay open. |
| I6.1 | Complete physical PPW5 testing, owner feedback and necessary refinements; establish the stable reference design before broader adaptive work. |
| I6.2 | Former I4.11 scope: architecture/UX review informed by PPW5 feedback, small/large display adaptation, Library grid customization, content/metadata resilience and cross-device compatibility. Deferred; no implementation authorized by this amendment. |
| I6.3 | Final PPW5 regression after shared changes and verification of other supported devices. |
| I7 | Release and maintenance, subject to existing owner approval and gates. |

User-adjustable system/UI font size is outside the current release scope. It is
an optional future backlog item subject to actual demand. Reading font size is
unchanged. This postponement never excuses actual layout defects or breaking
legitimate existing device compatibility; necessary PPW5 fixes remain in their
owning feature/device milestones. Exactly 166 canonical IDs remain.

### R02 final verification and scope

Final source: **1,986 workspace pass / zero fail / six ignored**, including eleven
focused local-resolution tests; strict Clippy/fmt, desktop/Kindle release and
read-only ELF guard pass. **16 shipping-binary scenes** and four actual-font
portrait/landscape long-reference renders are recorded in
[the R02 verification receipt](<../Verso Reader Redesign/artifacts/i49cr02/verification.json>).
The literal 42%/65% journey uses production Reader owners with a recording-stub
page worker; the real EPUB binary receipt records actual located references.
No percentages are fabricated to match the example. Nine ARM warnings remain.

The preexisting Drawer Sync tile is still **Unavailable** at baseline42e9ae89
and is unchanged by R02. The usable reviewed path is Drawer → Settings → Reading
→ Progress sync → Sync now. This remaining baseline limitation is not accepted
as a functional loss, deferred to I5, or silently claimed restored. C remains
not owner-accepted; this R02 review does not close overall functional parity.

### Existing I5 Finished timeout reproduced during R02 verification

The final-source workspace attempt reproduced
`finished_card_retry_retains_exact_destination_and_revalidates_before_closing`
at `screens/reader/tests/ending.rs:863` (worker readiness timeout). The unchanged
test passed in isolation, followed by a passing full workspace rerun. Both failed
attempt and rerun receipts are retained under `artifacts/i49cr02`. No assertion
or timeout was changed. This recurrence remains an open I5 investigation;
subsequent passes do not resolve it or any physical gate.

## I4.9.C-R01 — production Sync restored, owner review pending

The owner-approved exact-origin redirect trust policy, atomic grant/revoke and
credential invalidation are implemented through existing owners. Shipping Sync
uses the real guarded adapter and saved opt-in settings; default remains Off.
S01–S08 now include neutral time-provenance decisions, durable presented Go,
Retry/Return, passive/rotation preservation, current-vs-history consent,
account-scoped pending recovery and truthful partial/rejected outcomes.

[Current execution/security/parity record and final receipts](<../Verso Reader Redesign/specs/progress-sync.md>)
supersede earlier gated-C statements below, which are historical. C is **not
owner-accepted**. Exactly **166 canonical IDs**, `NETWORK_UPDATES=false`, I4.9.D,
I4.10.B, lifecycle/L07, I4.11, all I5/I6 investigations/physical gates and nine
inherited ARM warning investigations remain. No D, push, PR, deployment,
packaging or release. Stop for owner review.

Final verification: **1,975 workspace pass / zero fail / six ignored**; final
Reader **25/0**, durability **12/0**, protocol **16/0**, redirect trust **5/0**;
strict Clippy/fmt/diff, desktop, Kindle release and read-only ELF guard pass.
**103 final-binary scenarios**, **166 unique IDs** and independent local review
PASS. Final retained-Off guard/test-render delta from the full-workspace manifest
is explicitly scoped in the [verification receipt](<../Verso Reader Redesign/artifacts/i49cr01/verification.json>).
Nine inherited ARM warnings remain open. Desktop SHA-256
`1ce5974a742d5b3def7d3506b421dc809e5bc963b681cc1efe0cebb8ff0d2e3b`.


Implementation **`c9371016`**. Binary build base remains `c9a01563`; final source
and validation scope are pinned in the sibling R01 manifest. No rebuild was made
merely to change embedded Git metadata. Generic HTTP/URI changes are isolated for
selective review, with adapter API updates in the same compiling R01 commit.

## I4.9.C Progress Sync — gated local checkpoint, owner review required

B/R02 scoped local acceptance is separately recorded at native `93f65e4d` and
specifications `c90b7a6`. C now implements account-partitioned durable pending and
consent, generation-bound dispatch/Reader offers, saved-profile Test while Off,
truthful protected aggregate status and bounded same-origin original redirect
compatibility through existing owners. Production Sync remains gated: **C is
incomplete and not owner-accepted**. This is not complete functional parity.

The [C execution record](<../Verso Reader Redesign/specs/progress-sync.md>) maps all S01–S08 requirements,
original `141e247a` capabilities, actual deterministic evidence and exact blockers.
Cross-origin original `x-auth-*` forwarding is reproduced with synthetic fixtures;
trusted redirect alternatives require owner decision. S06 clock comparability,
full offer/presentation/rotation behavior and the remaining consent/recovery/UI
proof matrix remain C acceptance blockers, not accepted functionality losses.
General protocol commit **`5d18f7e1`**, application **`1f6be5cb`**:
**1,958 workspace pass / zero fail / six ignored**; strict workspace Clippy/fmt,
desktop and Kindle release build/read-only ELF guard pass. **26 final-binary UI
cases** and **166 unique IDs** pass. Nine inherited ARM warnings and earlier
intermittent failures remain open; this is not physical or provider acceptance.
Desktop SHA-256 `e27b69aecde05a907bd97d628549f896d77527555ef2c34e2aeb6d37e141611f`.

Exactly **166 IDs**; `NETWORK_UPDATES=false`, I4.9.D, I4.10.B, L07, I4.11, all I5/I6
and nine ARM warning investigations remain. No D, publication, push, upstream PR,
deployment, packaging or release. Stop for owner review of the gated checkpoint.

## I4.9.B local owner acceptance and C authorization — 14 December 2026

The owner explicitly accepts I4.9.B locally, including the R02 hybrid diagnostic
workflow, at general improvements `9a457af2`, application `1a901ea1`, native handoff
`d9bc5d7a` and specifications/evidence `430ca10`. This supersedes earlier B review-
pending statements only. It is scoped local acceptance, not complete functional
parity, real-provider, physical-device or release acceptance. Historical receipts
retain their exact scope. Exactly **166 canonical IDs** remain.

I4.9.C Progress Sync is authorized and **not owner-accepted**. Preserve all release
blockers: production Sync until consent/isolation/durability/cancellation/protocol
proof, `NETWORK_UPDATES=false`, I4.9.D real-provider acceptance, I4.10.B secure
computer entry/SSH provisioning/Transfer/report retrieval/housekeeping, I4.10
lifecycle/L07 Home crash notice, I4.11, every I5/I6 investigation and physical gate,
and nine existing ARM warning investigations. No D, push, upstream PR, deployment,
packaging or release is authorized. Stop for C owner review.

## I4.9.B-R02 hybrid diagnostics — final owner review pending

The owner approves safe standard reports plus optional local USB/offline review of
selected additional context. R02 demonstrates that workflow with existing private
computer tooling; ordinary standard reports need no extra review step. R01 typed
context remains, with focused kernel OOM/alignment categories added. No logger,
report interface, schema or dependency is replaced. General improvements must stay
independently reviewable and upstream-compatible where reasonably possible.

B is not owner-accepted. Runtime-only raw `/tmp` retrieval remains I4.10.B; the
pre-existing inaccessible Home crash notice remains I4.10 lifecycle/L07. Neither
loss is accepted or claimed restored. Keep all 166 IDs, C/D, I4.10.B, I5/I6,
production Sync and `NETWORK_UPDATES=false` gates. No future batch or publication.
[Approved procedure, evidence and remaining gaps](<../Verso Reader Redesign/specs/diagnostic-report-parity.md>).

## Mandatory functional parity amendment — owner review pending

The owner requires preservation of all legitimate original Verso capabilities.
Security gates are temporary: each must have a feature owner and explicit
restoration/security/usability acceptance. Permanent removal or material workflow
regression requires explicit owner approval; unresolved unapproved regressions
block release. The B security seal is not functional parity acceptance.

[Binding cross-cutting contract](<../Verso Reader Redesign/specs/implementation.md#mandatory-functional-parity-and-release-contract>)
and [verified original/current gap and restoration ledger](<../Verso Reader Redesign/specs/functional-parity.md>).
Mandatory owners: **C** complete Sync/consent/isolation/durability; **D** online
functionality/compatibility verification; **I4.10.B** convenient secure computer
credential/account entry, SSH provisioning, legitimate Transfer/diagnostic retrieval;
**B follow-up** diagnostic usefulness. **I5 Functional Parity Audit** independently
compares the complete implementation; known feature gaps cannot be postponed to I5.
Do not reopen insecure HTTP submission or private-key/raw-settings exposure.
No removal is approved. All 166 IDs, existing investigations/gates and owner data
remain. Documentation only; no future batch, push, deployment, package or release.

## I4.9.B Credentials & Provider Security — owner review pending

I4.9.B implements shared Store credential/profile transactions, safe presentation,
opaque generation-bound translation access, explicit atomic Server Save, redirect
and endpoint guards, private POSIX settings/archive modes, indeterminate-write
quarantine, SSH/raw-log Files protection and format-3 report projections.
Computer credential entry remains gated because Transfer uses unencrypted HTTP;
provider/removal remain authenticated and revision checked. Production Sync stays
gated; no history or pending records are sent/reassigned/discarded by Save.
Exactly **166 canonical IDs** remain. **B is not owner-accepted; C is not begun.**

Final application **`b4f9cd93`**: workspace **1,943/0/6**, strict Clippy/fmt,
desktop/Kindle build + read-only ELF guard, **18 security runtime / 7 web** cases
and **166 unique IDs** pass. **49 connectivity** scenarios are reused at `075648b6`
(the final change only shortens failure text). Independent review and final receipt/hash seal pass with no remaining
material in-scope finding; nine inherited ARM warnings and all I5/I6 gates remain.
Earlier position-waker/Finished timing failures remain explicitly unresolved.

[Actual inventory, guarantees, limitations, verification and independent review](<../Verso Reader Redesign/specs/native-implementation-plan.md#i49b--credentials--provider-security>).
All I5/I6 investigations/gates remain, including the position-waker recurrence,
Finished worker timeout/latest recurrence, grayscale, Library rebuild, post-rename
fsync, legacy Drawer, backups/archives and real/long-running services.
`NETWORK_UPDATES=false`, consent/account and trust/signature gates remain.
I4.11 stays planned after I4.10; no new geometry/font/density work or canonical IDs.
No push, deployment, packaging or release. Stop for owner review.

## I4.9.A local owner acceptance — 14 December 2026

The owner's P0 request explicitly accepts I4.9.A at application **`961914cf`**,
native handoff **`c9f8ddfc`** and specifications/evidence **`2b8240c`**, with
**166 canonical IDs**. Retained final-source evidence: **1,924 workspace passed,
zero failed, six ignored; 49 final-binary scenarios; 48 adaptive-fit cases;
Kindle cross-build and read-only ELF guard passed**. Nine ARM compile warnings
remain; desktop strict Clippy is not strict ARM lint or physical acceptance.
This separate local acceptance supersedes earlier review-pending status only;
historical receipts retain their exact scopes. P0 precedes I4.9.B and authorizes
publication preparation only. First native remote publication requires separate
explicit owner authorization; no push, release, package or deployment is authorized.
Design Explorer remains local. I4.9.B/I4.10, production Sync consent/account gates,
`NETWORK_UPDATES=false`, every I5 investigation and every I6 gate remain open.

## P0 remote publication preparation — 14 December 2026

I4.9.A owner acceptance is separately committed at `87e8a5f2`. P0 precedes
I4.9.B and prepares only `refs/heads/redesign` for the public owner fork
`thienel/Verso`; origin is `https://github.com/thienel/Verso.git`, with no configured
upstream remote. Observed remote master is `141e247a`; redesign is absent.
No current GitHub Actions workflow matches a plain redesign branch push.
Release/tag/manual/scheduled distribution workflows retain upstream destinations
and require separate review before any distribution authorization. README now
scopes upstream device/release claims; NOTICE names the scoped Literata UI face.

The local P0 report in the design workspace retains full-history audit scope,
dependency/remote evidence and nine ARM warning classifications. Development-only
capture/foundation dead-code warnings and inherited helpers are deferred to I5;
compile success does not prove strict ARM lint or hardware acceptance.
First native publication requires separate explicit owner authorization. No push,
tag, release, package, deployment, workflow change or production-code change is
performed by P0. The Design Explorer remains local.

I4.11 A–E (adaptive audit, responsive foundation, independent Library density,
content/metadata resilience, regression) is planned after I4.10 and before I5.
Font-size implementation is conditional on audit feasibility and owner approval;
no percentages, slider or Large Print Mode are approved. Preserve Default and
166 IDs. For remaining I4.9/I4.10 prefer shared typography tokens and measured
content-dependent layout; do not reopen accepted batches solely for this rule.
Preserve every I5/I6 investigation/gate, production Sync consent/account isolation,
credential/archive/backup protections and `NETWORK_UPDATES=false`, including the
latest Finished worker timeout, grayscale, position waker, Library rebuild,
post-rename fsync, legacy Drawer, real providers/services and long-running
SSH/Transfer recovery. I4.9.B remains unstarted. Stop for owner publication approval.

## I4.9.A final combined refinement — final owner review pending

Owner approves baseline `3df13a24` / native handoff `818a2593` / specs `1b17fba`
subject to A-R01–A-R08. Final application **`961914cf`** implements compact truthful
pending/Unknown/failure presentation, one bounded unexpected-Off recovery in the
incumbent Keeper, dependency-specific cleanup guidance, File transfer after three
radio/service toggles and a separate shared durable Automatic policy section in
Settings and grouped Drawer. No new scheduler/service/schema/widget candidate or
entry/exit radio policy. Exactly **166 IDs /14widget candidates** remain.

Fresh final-source: **1,924 workspace passed /zero failed /six existing ignored**;
strict Clippy/fmt/diff, desktop build and **49 final-binary scenarios PASS**.
Desktop SHA-256 `a89c6f614083ad72228a481b692b064b3d1190788ed667305f23da19a0332902`.
Existing I1 tools were recovered: official Rust1.100.1/LLVM23.1.5, Zig0.17.1,
cargo-zigbuild0.24.1. Final ARM release build and read-only ELF guard **PASS**;
nine compile warnings remain, no strict ARM lint or physical acceptance claimed.
The older unavailable-tooling conclusion is superseded. No install/upgrade,
redundant target, owner-data cleaning, package or deployment.

Two existing sheets separate final-binary runtime from injected native fixtures;
48 actual-font fit cases,166ID/9capture design, pagination and14candidate integrity
checks pass. Four independent finding groups are source-resolved (two MUST FIX,
two SHOULD REFINE); final independent source/hash/receipt/visual seal is complete
at `961914cf`, with no remaining material in-scope finding. An interim I5 Finished worker
failure is preserved separately; final passes do not close it or any I5/I6 gate.
Production Sync consent/account isolation, NETWORK_UPDATES=false and every C/D
credential/archive/raw-preference protection remain. Full later I4.9/I4.10 stays
deferred. I4.9.B is unstarted. I4.9.A is **not owner-accepted**. Local commits only;
no push, deployment or packaging. Stop for final owner review.

[Authoritative refinement/review/evidence](<../Verso Reader Redesign/specs/native-implementation-plan.md#i49a-final-combined-refinement--a-r01a-r08>).

Earlier handoffs below keep their original historical source/binary scope.

## I4.9.A Connectivity Foundation — local implementation, owner review pending

The existing Keeper and Drawer/service owners now share direct radio intent,
independent Automatic policy, request generations, acknowledged dependency shutdown
and truthful pending/readback. Native Automatic default remains true. Online
requests own leases through socket quiescence; cached tabs are passive. Production
legacy Sync is capability-gated pending consent/account isolation; NETWORK_UPDATES=false
and all C/D security/raw-preference protections remain. Exactly **166 IDs** remain.

Fresh source: **1,907 workspace pass / zero failures / six existing ignored**;
strict Clippy/fmt/diff pass. Independent read-only review's eight finding groups
are corrected with production-owner regressions. Final application **`3df13a24`**
and desktop binary SHA-256
`5a224d858e9532a836e067d62c5c8bd57796fa8992f9c576a2a453ded12e57f7`
pass **37 final-binary scenarios**. Two comparison sheets separate runtime from
injected native fixture rendering; fresh design/pagination/widget checks pass.
Final independent source/receipt/hash/visual seal is complete at `3df13a24`,
with no remaining material in-scope finding.
Kindle build is blocked by missing cargo-zigbuild/incomplete
Rustup; desktop simulation does not prove Kindle radios, Bluetooth or Linux PID/
process/lock cleanup. All I5 and I6 gates and later I4.9/I4.10 product work stay open.
I4.8.D and overall I4.8 acceptance are separately recorded below. I4.9.A is **not
owner-accepted**. No push, deployment or packaging. Stop for owner review.

[Authoritative ownership, review, receipts and open gates](<../Verso Reader Redesign/specs/native-implementation-plan.md#i49a--connectivity-foundation>).

## I4.8.D local owner acceptance — 14 December 2026

Owner “Implement I4.9.A — Connectivity Foundation” accepts I4.8.D application
**`184202a8`**, native handoff **`9116ed3a`** and specifications/evidence
**`0454591`**, with exactly **166 canonical IDs**. This separate acceptance
supersedes historical D review-pending statements; historical receipts keep their
original source/binary scope and do not establish physical acceptance.

## Overall I4.8 local owner acceptance — 14 December 2026

The same owner request separately accepts the complete I4.8 A–D baseline.
I4.9.A Connectivity Foundation is authorized and **not owner-accepted**.
Later I4.9/I4.10 batches, every unresolved I5 investigation and every physical I6
gate remain open. Preserve `NETWORK_UPDATES=false`, security and legacy preferences.
No push, deployment or packaging. Stop for I4.9.A owner review after implementation.

## I4.8.D combined refinement — D-R01–D-R08, final owner review pending

Approved D-R01–D-R08 restores compact dictionary summaries/actions, normal Off
Details contrast, shared underlined catalog search, editorial pack metadata,
local canonical placement picker, credential action/divider/guidance and centered
version/compact Downloads presentation through existing native owners. Known
local modules remain visible with remote jobs gated; Installed never borrows an
unproven catalog-version size. No transaction, Reader anchor or credential/access
owner is replaced. Exactly **166 canonical IDs** remain; D is **not owner-accepted**.

Final application **`184202a8`**: **1,889 workspace pass / zero failures /
six existing ignored**, strict Clippy/fmt/native build and **40 final-binary
scenarios pass**. Three signature-verified native fixture renders are separate
from runtime evidence; four existing sheets are updated in place. Canonical
166-ID and pagination checks are fresh; unchanged canonical typecheck/build is
historical at `37c8161`. The independent A–E review found one MUST FIX and two
SHOULD REFINE issues; all three are corrected at `79f71b91`. Final read-only
recheck at `184202a8` confirms resolution with no remaining material A–E finding
or new unresolved design decision.

The original `NETWORK_UPDATES=false`, every I5 investigation and physical I6
gate remain. I4.9/I4.10 services/lifecycle/security stay deferred. No push,
deployment or packaging. Stop for final owner review.

Binary SHA-256: `fa21d33b77cd57279de8cdf21fe8386e7b481a1d2778bc00163e0a6a55787a4f`.
[Authoritative refinement record](<../Verso Reader Redesign/specs/native-implementation-plan.md#i48d-combined-refinement--d-r01d-r08>).

## I4.8.D Dictionaries & System Preferences — local implementation, owner review pending

D reuses the accepted Settings shell, dictionary worker/preferences/catalog,
Google/DeepL Store/parser, native Updates/module, setup/report, Exit/SSH and
live Developer owners. Primary sets, checked language transfers, independent
flags/order, resource inventory, fullscreen catalog/details, direct Word forms/
Adaptive–Fixed and presence-only credential controls are integrated. Sensitive
drafts are blank/obscured, discarded on sleep/dismissal and held during pending
writes/rebuilds. Raw settings and C recovery archives remain confidential through
Transfer even in Developer mode; report success requires an actual local file.
Exactly **166 canonical IDs** remain. D is **not owner-accepted**. C acceptance is
recorded separately at native `27409fc4` / specifications `17a5921`.

Final application **`79b07d6e`** (`79b07d6eab11a08ba60188a058a7c3ebee92269a`):
**1,887 workspace tests pass / zero failures / six existing ignored** with
`TMPDIR=/private/tmp` and default concurrency. Strict Clippy, fmt/diff and native
desktop build pass; 35 final-binary scenarios pass. Binary SHA-256:
`2844316a79e0d4a7f77513611a0ea03742f515478c3b1671294f16a1b8450769`.
The earlier `29a6f1d2` full run reproduced the existing Finished worker timeout
(1,886 pass / one failure / six ignored); an isolated pass and final workspace
pass do not resolve I5. No timeout or assertion was weakened.

Frozen design typecheck/build, shared pagination and canonical checks pass:
exactly 166 IDs. Exactly four sheets and structured receipts distinguish
final-binary evidence from two signature-verified catalog/pack fixture renders,
with zero fixture jobs/installs and no real online or physical-device acceptance.
See the [authoritative D execution record](<../Verso Reader Redesign/specs/native-implementation-plan.md#i48d--dictionaries--system-preferences>)
for defaults, native owners, agent contributions, checkpoints, security limits
and all four sheets. This handoff changes documentation only; the binary stays
pinned to the final application above.

I4.9/I4.10 scheduling/security and full lifecycle integration remain deferred;
compatible native handlers and dictionary job machinery are retained.
The fork’s existing `NETWORK_UPDATES=false` gate blocks release/module and
dictionary catalog/pack operations; it stays unchanged and is disclosed truthfully. All I5 investigations and physical I6
gates stay open, including legacy drawer I5.2.A and archive/backup security.
No push, deployment or packaging. Stop for owner review.

## I4.8.C local owner acceptance — 13 December 2026

Owner “Implement I4.8.D — Dictionaries & System Preferences” accepts native
application **`fddf9a67`**, native handoff **`652b95e0`**, specifications/evidence
**`9743e85`** and approved orientation amendment **`2874390`**, with exactly
**166 canonical IDs**. This separate acceptance supersedes earlier C
review-pending statements; historical evidence retains its original scope.
I4.8.D is authorized and is **not owner-accepted**. I4.9/I4.10 service work and
all physical I6 gates remain deferred. Preserve I5 Reader grayscale, Finished
worker timeout, asynchronous position waker, intermittent Library rebuild,
indeterminate post-rename fsync, incompatible legacy drawer reconciliation
(I5.2.A) and archive/backup security investigations. No push, deployment or
packaging. Stop for owner review after D.

## I4.8.C final combined refinement — owner review pending

C-R01–C-R06 implement approved canonical amendment `2874390` at native
`2b8342c1` / final application `fddf9a67`. Final workspace 1,869 pass, zero
failures, six ignored; strict Clippy/fmt/native desktop build and 15 affected
final-binary scenarios pass. The sole security subagent audited read-only:
historical raw settings archive was downloadable to authenticated Transfer
clients. Authoritative Files confidentiality and every-component FAT spelling
checks now deny archive/backup/temp/direct/alias access even in developer mode;
31 Files regressions use synthetic data and preserve local originals. Reading
previews are three relative Aa alternatives; manual save/application failures
retain the contextual panel. Settings Orientation stays unchanged. Existing
baseline receipts remain historical; four existing sheets update affected regions.
Exactly 166 canonical IDs remain. Legacy reconciliation is I5.2.A; all existing
I5/I6 gates and I4.9/I4.10 boundaries remain. C is not owner-accepted; D is
unstarted. No push, deployment or packaging. Stop for final owner review.

## I4.8.C final verification — owner review pending

Final application source **`2f6e942b`**: **1,865 workspace tests pass**, zero
failures, six ignored, with canonical TMPDIR at default concurrency. All 63
focused drawer checks, strict Clippy/fmt/diff, native desktop build and 57
final-binary scenarios pass. Binary SHA-256:
`29bd51b8fb0aa236e5b2188da4c89979e92373f68f4f0b6cc5996a04eabc989b`.
Exactly four fresh comparison sheets and structured receipts are retained in the
design workspace's I4.8.C execution record. The earlier working-source I5 Finished
worker timeout at ending.rs:863 remains unresolved, alongside Reader grayscale,
async position waker, intermittent Library rebuild and post-rename fsync outcome.
All physical I6 gates remain open; simulator evidence is not hardware acceptance.
B acceptance stays separate. C is **not owner-accepted**; D is unstarted.
I4.9/I4.10 services remain deferred. No push, deployment or packaging. Stop for review.

## I4.8.C Adaptive Top Drawer — local implementation, owner review pending

The shared native App drawer adopts frozen 25A/25B and 66A–67C with top portrait /
288 px right landscape geometry, fixed Home/Settings, native lighting and complete
0–9 visible widget grids. Store retains independent visibility, valid 3–9 choices,
raw/versioned original preferences and unknown fields. Selected/Available edits use
one asynchronous acknowledged atomic Store write, measured Universal Pagination,
retry and rotation context. Incompatible legacy writes remain deferred with incumbent
reading projection; post-rename indeterminate outcomes remain quarantined for the
session. The shared connection adapter never relabels manual Wi-Fi hold as direct
radio control. I4.9 owns direct Wi-Fi/remote Sync; I4.10 owns Transfer integration.
B acceptance is separately recorded against `8bc6b941` / specs `d8bf37d`.
Exactly 166 canonical IDs remain. C is **not owner-accepted**; D is unstarted.
Retain Reader grayscale restoration, Finished worker timeout, position-writer async
waker, intermittent Library rebuild and indeterminate post-rename fsync investigations,
and every physical I6 gate. No push, deployment or packaging. Stop for owner review.

## I4.8.B local owner acceptance — 13 December 2026

Owner “Implement I4.8.C — Adaptive Top Drawer” accepts native I4.8.B
**`8bc6b941`**, against specifications **`d8bf37d`** and exactly **166 canonical
IDs**. This separate local acceptance supersedes prior B review-pending statements;
historical receipts keep their original source/binary scope. I4.8.C is authorized
and is **not owner-accepted**. I4.8.D, I4.9/I4.10 services and all physical I6 gates
remain deferred. Preserve the I5 Reader grayscale, Finished worker timeout,
position-writer asynchronous waker, intermittent Library rebuild and indeterminate
post-rename fsync investigations. No push, deployment or packaging.

## I4.8.B Fit/Fill landscape micro-refinement — owner review pending

Only the shared compact illustration changes, against native `36e907f8` / specs
`dfdf388`. One 96×60 source contains a sun (25,13,r7), mountain ridge and tree at x86.
The 48×60 target uses proportional contain/center-cover: Fit shows all content with
white bars; cover exposes source x24–72, partially cropping the sun and excluding
the tree. Native inverse pixel-center sampling and canonical nested SVG use this
same geometry. Illustration pixels are black/white only; no assets/dependencies.
Picker layout, type, targets, guidance, preferences and actual sleep renderer are
unchanged. Only Sheet C is refreshed; other verification is historical/reused.
Two focused native tests, strict Clippy/fmt/native build, canonical typecheck/build
and focused browser checks (both orientations, 166 IDs) verify this scope.
B remains not owner-accepted. B-R01–B-R06 stay closed to this scope; all recorded
limitations, Library rebuild failure and I5/I6 investigations remain open, including
post-rename fsync indeterminacy. No C, push, deployment or packaging. Stop for review.

## I4.8.B final combined refinement — owner review pending

Final application source **`ebf4433d`**: final workspace **1,855 pass / zero failures /
six ignored**; strict Clippy/fmt/build and **53 final-binary scenarios** pass.
All 75 Settings, seven progress-import
and 11 position-owner tests pass. Earlier `e5217e02` reproduced an unchanged Library
rebuild assertion (`moving.rs:1043`, zero versus nine empty folders): 1,854 pass,
one fail, six ignored. An isolated rerun and the final full suite pass, but its cause
remains unresolved. Binary receipts and fresh B/C/D sheets live in the design
workspace's I4.8.B final combined refinement record. A and unaffected evidence stay
historical at application source `46ae1312`.

B-R01–B-R05 restore the approved font/keyboard, shared Fit/Fill and compact
Library-action presentation. B-R06 conservatively classifies changed EPUB/FB2/TXT
locations as Need attention: no existing bounded, cancellable offline resolver
can prove an exact location without full pagination or interactive mutations.
PDF/comic mappings retain their existing adapter and conditional position FIFO.
The prior checksum/DOM/syntax-only Ready policy is superseded. Exactly **166 IDs**
remain. B is **not owner-accepted**; C/D are unstarted. All three I5 investigations,
post-rename fsync indeterminacy (I5.2), and every physical I6 gate remain open.
No push, deployment or packaging. Stop for final owner review.

## I4.8.B Display, Interface & Library Preferences — local implementation

Final application source **`46ae1312`**: 1,853 workspace tests pass (six ignored),
strict Clippy/fmt/build and 55 final-binary scenarios pass. The earlier I5 Finished
worker deadline reproduced in this batch remains unresolved.

B adopts canonical 70A/70C/70D/71A/71B through existing Settings/PageId,
Store changed-leaf persistence, shared pagination and native display/sleep owners.
Discovery edits are drafts until atomic Save & rescan. Bulk KOReader progress is
separate from legacy setup/annotation import: revisioned consent and conditional
position FIFO writes preserve status, opened times, pins and statistics. Active
Reader ownership wins. Native checksum/DOM/syntax gates are conservative; actual
flowing-location resolution remains an open-time check, not offline proof.
Exactly **166 IDs** remain; 70B stays retired. B is not owner-accepted. C/D,
I4.9/I4.10 and physical I6 gates remain deferred. Keep all three I5 investigations
open. Main centralizes final tests/captures and records source/binary provenance in
the design workspace execution record. No push, deployment or packaging.

## I4.8.A local owner acceptance — 13 December 2026

Owner “Implement I4.8.B — Display, Interface & Library Preferences” accepts native
I4.8.A **`4fe122f2`**, against specifications **`e574e96`** and frozen Tap Zones
**`00c9d155`**. This separate local acceptance supersedes prior A review-pending
statements; historical receipts retain their original scope. Exactly **166 canonical
IDs** remain. Only I4.8.B is now authorized; B is not owner-accepted. C/D,
I4.9/I4.10 services and all physical I6 gates remain deferred. Preserve all three
I5 investigations. No push, deployment or packaging.

## I4.8.A final combined refinement — local implementation, owner review pending

A-R01 adds semantic Home progress aliases at the real Library & Home registry owner.
A-R02 adopts root Close in canonical 68A/68B while preserving child Back/caller state.
A-R03 implements frozen canonical `00c9d155`: centered x20–80% top y0–15% opens
existing App Top Drawer directly, bottom y85–100% opens existing Reader Menu.
Only the final eligible Reader tap fallback changes; physical bookmark, links,
annotations, selection, gestures, overlays and hardware owners retain precedence.
Saved Standard/Mirrored/Halves values, defaults and atomic changed-field writes
remain unchanged. Picker presentation stays local. Two focused comparison sheets
and structured verification live in the design workspace's refinement record.
Exactly 166 IDs remain; A is not owner-accepted. B/C/D, I4.9/I4.10 and every I6
gate remain deferred. Keep all three I5 investigations open even after passing runs.
No push, deployment or packaging. Stop for final owner review.

## I4.8.A Settings Shell & Reading — local implementation, owner review pending

The owner accepts I4.7 `a558b8e4` against canonical `43f8c5b`, recorded separately
at native `da19db1b` / specifications `5e19874`. Slice A adopts six-root Settings,
actual capability-filtered Search, Reading controls/defaults and the accepted
Library & Home 62A/62B route. Existing PageId/app stack, Store/atomic changed-field
writes, annotation defaults and R04 owners remain authoritative. Settings entry
and Retry preserve required saves, Reader drafts, position and Return; rotation
retains collection focus and the open-book advanced-typography snapshot.
Exactly **166 canonical IDs** remain. A is **not owner-accepted**. B (display,
interface, discovery/import), C (adaptive drawer/widgets), D (dictionary/system)
and I4.9/I4.10 service lifecycles remain deferred. Existing safe native detail
routes are retained without claiming later canonical adoption. All three I5
investigations and I4.9/I6 gates stay open. No push, deployment or packaging.
Stop for owner review. Fresh source/binary receipts and exactly three review
sheets are recorded in the design workspace's I4.8.A execution record.

## I4.7 local owner acceptance — 13 December 2026

Owner “Implement I4.8.A — Settings Shell & Reading” accepts native I4.7
**`a558b8e4`**, against canonical/specifications **`43f8c5b`**. This separate local
acceptance supersedes earlier I4.7 review-pending statements; their verification
remains historical evidence, not fresh I4.8 evidence or physical acceptance.
Exactly **166 canonical IDs** remain. I4.8 is split into **A: Settings Shell &
Reading**, **B: Display, Interface & Library Preferences**, **C: Adaptive Top
Drawer**, and **D: Dictionaries & System Preferences**. Only A is authorized.
Progress-sync network/configuration and S01–S08 lifecycle integration remain I4.9;
setup/transfer/update lifecycles remain I4.10. I4.8.A is **not owner-accepted**.
Preserve I5 Reader grayscale restoration, recurring Finished worker timeout and
asynchronous position-waker investigations, plus every I4.9/I6 gate. No push,
deployment or packaging. Stop for owner review after A.

# Agent guide for Verso

Verso is a fast, modern e-reader for jailbroken Kindles, written in Rust:
crengine for books, FBInk for the e-ink screen, and a desktop simulator for
development. It is in public beta.

## What to read

- **Always:** this file, the code you're changing, and its `//!` module comment.
- **Split modules:** a big `foo.rs` keeps its types and has children in `foo/`,
  with tests in `foo/tests.rs` plus `foo/tests/*.rs`. Pick a file with
  `rg -n '^//!' <dir>` instead of opening the parent whole.
- **For design work:** [docs/architecture.md](docs/architecture.md). For device
  facts: [docs/kindle-notes.md](docs/kindle-notes.md). For what the user sees:
  [docs/user-guide.md](docs/user-guide.md).
- **The plan the task names**, if any. Read other plans, `notes/archive/` or
  `notes/research/` only when asked.
- **Big docs by section.** `docs/architecture.md` and `docs/user-guide.md` are
  long: list their headings with `rg -n '^#' <file>` and read only the section
  you need.

`notes/` is the maintainer's private, gitignored notes folder (plans, research,
archive, roadmap, skills). It may not exist in your checkout. It is its own git
repository: commit changes to it with `git -C notes …`, never in this one, and
don't link paths inside it from public files.

## Where things live

| Path | What |
|---|---|
| `crates/verso` | The app (`desktop`, `kindle` or `kobo` feature): `app.rs`, `screens/`, `ui/`, `gfx/`, `document/`, `store/`, `platform/`, `transfer/`, `update/` |
| `crates/crengine-sys` | Builds and binds crengine; `CRENGINE_FIXES` in `build.rs` patches a copy |
| `crates/fbink-sys`, `crates/hunspell-sys` | FBInk bindings; Hunspell with a safe stemming wrapper |
| `crates/verso-update` | Release manifests, signatures, the `verso-release` packaging tool |
| `crates/verso-dict` | The dictionary index format, prebuilt index adoption, and the pack builder (`vdict-build`) |
| `crates/verso-wordforms`, `crates/verso-mdns` | Word-form packs (`vwf-build`); the mDNS responder |
| `third_party/` | Git submodules. Never edit; fix at build time instead |
| `dist/` | Launcher (`verso.sh`), KUAL entry, release components, `dictionaries/packs.toml` (the dictionary packs) |
| `scripts/` | Deploy, package, Kindle tools, `perf/`, simulator captures (`capture-*.py` on the shared `sim.py`) |
| `crates/verso/tests/fixtures` | Original EPUB fixtures for tests and captures |

## Frozen redesign geometry — I2.2-R policy

- Owner-approved 10 December 2026: implement the frozen 360×480 / 480×360
  composition first, using a uniform viewport transform, native text measurement
  and pixel rounding. Preserve proportions, density, typography and panel geometry
  across Kindle models. UI coordinates stay independent of document font settings.
- Millimetres diagnose usability; they do not impose minimum allocations that
  change the design. The prior 12.8 mm normal / 11.6 mm Stepper policy is superseded.
- Keep visual rectangles, hit rectangles and layout allocation separate. Expand
  hits only into disjoint available space, without moving/resizing the visuals.
- Report real overflow, illegibility or unsupported viewport/input constraints.
  Device-specific adaptations or redesigned layouts require explicit owner approval.
  Do not automatically shrink text, paginate another group or widen a frozen panel.
- Adopt this policy through existing shared controls; leave unrelated legacy
  callers intact. Preserve native fonts, grayscale, INK_FILL and refresh ownership.

## Commands

| Command | What it does |
|---|---|
| `cargo sim` | Desktop simulator (`-- --screenshot out.png --tap x,y …` renders headless; see `main.rs`) |
| `cargo test` / `cargo test -p verso <filter>` | Full suite (seconds) / targeted tests |
| `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` | Lint and format checks |
| `cargo kindle-build` | Release build for the Kindle (armv7, cargo-zigbuild) |
| `cargo kobo-build` | Release build for the Kobo (in progress; output in `target/…/kobo/`) |
| `scripts/deploy.sh [--no-run]` | Build, install on the Kindle, run through the launcher, stream the log |
| `scripts/kindle-awake.sh on\|off\|status` | Keep the Kindle from sleeping during device work |
| `scripts/kindle-screenshot.sh [out]` | PNG of the Kindle's screen (read-only) |
| `scripts/test-launcher.sh` | Launcher update and rollback tests with fake Kindle commands |
| `scripts/test-package.sh`, `scripts/test-release.sh` | Package from existing Kindle and Kobo builds (licenses, ELF guard); `release.sh`'s pre-release guard and the release asset names |
| `scripts/package.sh [--kobo]` / `scripts/sign-release.sh` | Build a release / sign it, Kobo's too if packaged (the user signs: the key has a password) |

## Rules that break things

- **Threads.** The main UI thread never blocks on the engine, disk scans or the
  network. Only `verso-book` calls crengine, and stale replies are dropped by
  generation. Only `verso-dictionary` owns dictionary files and Hunspell. Call
  `prelayout.before_open` before opening a book. Worker clones of `Store` strip
  the service handles (no self-cycles). Table: architecture.md §3.
- **Position writes.** A page enters `verso-position` only from
  `Reader::after_present()`, after it reached the screen. Every write about a
  book (position, status, language, seen) goes through that one FIFO.
  `books/<id>.json` is authoritative; `home.json` and `opened.json` are derived.
  Close, sleep, relayout and quit send `Flush`. Details: architecture.md §5.
- **Durable writes** go through `store::atomic_bytes`. Annotation records are
  immutable: write a new record and swap the manifest.
- **Damage and refresh.** Screens redraw the whole scene; `FrameDiff` finds what
  changed. Widgets *hint* a mode for their area and screens *force* refreshes;
  don't present from a screen. `Fast` is black and white only and leaves debt
  that gets a `Ui` pass on lift; `Full` flashes, so use it only where
  architecture.md §4 says. Keep refreshed areas tight: a change that grows them
  costs time on e-ink.
- **Fonts.** Every font in the configured folders must register, or every cached
  `.cr3` is invalidated.
- **The launcher owns the Kindle UI.** Rust never signals Amazon's processes.

## On the Kindle

It's someone's own reading device (`ssh kindle`). Follow the `verify` skill
(`notes/skills/verify/`) for readiness, wake/app-closing and verification steps;
these safety invariants always hold:

- Write only inside `/mnt/us/verso`, `/mnt/us/extensions/verso` and `/tmp`, plus
  `/mnt/us/documents/Verso.sh` (the library launcher). Writing `/dev/fb0` and
  sending touches to `/dev/input/event1` while Verso has grabbed it are fine.
- Never run `mntroot`, `dd`, a factory reset or a firmware update, and never
  touch `/var/local`, `/etc` or the jailbreak files.
- Never kill or pause Amazon's UI by hand; only Verso's launcher pauses and
  resumes it. Stopping a running Verso or KOReader cleanly (`SIGTERM`) is fine.
- Keep the user's books, settings and reading state; experiment in isolated
  state under `/mnt/us/verso/<name>-check`. When done, leave the Kindle UI
  running, awake mode off, and the latest build installed
  (`scripts/deploy.sh --no-run`).

## What goes where

| Knowledge | Goes in |
|---|---|
| How the parts fit: crates, layers, threads, data flow, file formats, cross-module rules | `docs/architecture.md` (about 400 lines) |
| How one module works inside | Its `//!` doc comment |
| Why code looks odd and must not be "fixed" | A comment at that code |
| What the user sees and does | `docs/user-guide.md` (no line budget; see below) |
| Device facts | `docs/kindle-notes.md` (about 400 lines) |
| Measurements, timings, verification results | The commit message; `notes/` if worth keeping |
| History, rejected options, planning debate | `notes/` only |

For the agent docs (`architecture.md`, `kindle-notes.md`), test each line:
would an agent make a mistake without it, and can't it find this out from the
code in a minute? Otherwise leave it out. A change that would push one past its
budget first cuts or merges something.

The user guide is for readers, not agents, so it has no line budget. It covers
what users see and do, how to do it, defaults, and the limits they'll run into.
It leaves out internals, history, notes about one release, and lists the screen
already shows. Write full, plain sentences, one idea per sentence. To make
room, cut a whole fact that doesn't earn its place; never shorten a sentence
until it's hard to read. Test: would someone new to Verso understand it on the
first read?

When a plan is done, update the public docs for what the feature added or
changed, and move the plan to `notes/archive/` (listed in its `README.md`).

## Tests

- **One test per rule**, at the lowest level that shows it. Before writing one,
  ask what regression it catches that no other test does. Extend an existing
  table or scenario rather than adding a near-copy.
- Targeted tests while working; the full suite, `cargo clippy --all-targets -- -D warnings`
  and `cargo fmt --check` once before committing, plus `cargo kindle-build` when
  changing Kindle-only code.
- Simulator captures only for new or changed UI, in one orientation unless the
  layouts differ. Device checks only for what needs the device: touch, refresh,
  device integration, performance on paths with a target.
- Extend the shared helpers (`scripts/sim.py`, `scripts/perf/redraw.py`) instead
  of writing new scripts from scratch.

## Commits

- **One commit per finished plan phase**, with its status markers updated in the
  plan (and committed in `notes/`). Split a genuinely large phase into a few
  self-contained commits, not a stream of small ones. Don't wait to be asked.
- **Bug fixes** get their own commit right after fixing and validating, unless
  something requested is undone or needs the user's decision: then report.
- Keep unrelated workspace changes out of a commit.
- **Issues.** When the work fixes a GitHub issue, end the message with
  `Fixes #N`; use `Refs #N` if it only partly addresses it or the issue stays
  open for more work. If you don't know the issue number, ask. Never comment
  on, label or close issues yourself.
- **Docs-only changes need no builds, tests or linters.** For code, validate once
  before committing and reuse passing results while the code is unchanged; a
  test run counts as a build.
- Messages: a one-line summary, then a few lines on what and why, and any
  measurements.
- Never push, force-push, rewrite history or change a `third_party/` submodule
  pointer without asking.

## Worktrees

- Run a plan's phases, and anything on the Kindle or in the emulator, one after
  another in this checkout: each phase builds on the commit before it, and
  there is one device.
- Use a worktree only for independent work that ends in its own commit and
  doesn't edit the files that work running beside it edits. Its first build
  takes about a minute and 3 GB.
- Create one with `scripts/worktree-create.sh <name>` (it prints the path)
  and remove it with `scripts/worktree-remove.sh <name or path>`, not with
  `git worktree` directly. The script links `notes/`, `testbooks/` and the
  skills to the main checkout's and fills `third_party/` from it without the
  network. `notes/` there is the shared one; commit to it with `git -C notes`
  as usual. Removal refuses a worktree with uncommitted changes.

## Working with the user

- **Questions get answers; instructions get action.** "How would we…", "what do
  you think…", "can we…": research and answer, then wait. "Implement Phase 5",
  "fix this", pasted text with "implement this": do it, no second go-ahead.
- **Work from the plan the task names** and keep its status markers (✅ 🔄 ⬜)
  current. Make routine decisions yourself. For significant ones (a new library,
  an engine, an approach) explain the tradeoffs with a recommendation first, and
  record a short "Decision / Why" note in the plan.
- **Ask for help** when you need the user to do something, and say why.
- **Write-ups go to `notes/`.** When asked for a document, write-up or
  findings, write markdown in `notes/` (e.g. `notes/research/<topic>.md`), not
  a hosted document.
- **Push back** plainly on features that are very hard, unconventional or likely
  to hurt performance.
- **Check outside facts that carry an answer.** When an answer or pushback rests
  on what KOReader, Amazon's reader, the hardware or a library does, check it
  first: `third_party/` headers and source, `docs/kindle-notes.md`, then the
  web. If you can't, say it's unchecked and don't let the recommendation hinge
  on it.
- **Beta compatibility:** refactor internal code cleanly without shims,
  but keep existing users' books, settings, reading state and annotations
  working across updates (migrate or fall back cleanly when changing persisted
  formats).

## I4.7 Statistics — implementation checkpoint, owner review pending

The owner accepts I4.6.F `5045e24c` against specs `67ca88b`, closing I4.6.
I4.7 adopts the nine frozen Statistics frames through the existing journal,
aggregate, Store preferences and position FIFO. Read-health stays read-only and
bounded; never acquire the statistics writer lock for a screen query. Preserve
last-valid provenance and exact failed goal intent. Exactly 166 canonical IDs
remain. I4.7 is not owner-accepted; I4.8 is unstarted. I5 grayscale concurrency
and all I4.9/I6 gates remain open. No push, deployment or packaging.
