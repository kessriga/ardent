---
id: TASK-69
title: Validate and publish one complete action through a shared executor
status: Done
assignee:
  - '@codex'
created_date: '2026-12-18 01:15'
updated_date: '2026-12-28 18:17'
labels: []
dependencies:
  - TASK-68
references:
  - AOM.md
  - openspec/specs/source-actions/spec.md
  - openspec/specs/stored-view-properties/spec.md
  - openspec/specs/sync/spec.md
  - >-
    backlog/decisions/decision-12 -
    Ardent-hosts-the-agent-and-applies-structural-source-actions.md
  - openspec/changes/archive/2026-12-28-task-69-action-executor
documentation:
  - backlog/docs/doc-3 - Ardent-architecture-migration-plan.md
  - backlog/docs/doc-4 - Ardent-architecture-analysis.md
type: task
ordinal: 69000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A source rename can rewrite stored fields and references outside the edited file. Preview and publication currently
reconstruct parts of that result separately. Use a Markdown heading rename with a stored value and an incoming reference
from another file to establish the contract for one atomic action. Other writers migrate separately.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A shared action crate checks one complete proposal for direct execution and reviewed execution.
- [x] #2 Only a validated change can authorize one write. A preview or incomplete draft cannot authorize a write.
- [x] #3 The proposal includes source, tag, view, declaration and reference changes and all input revisions.
- [x] #4 Under lock, recheck grants, support, restrictions, preconditions and recorded reads, including absence.
- [x] #5 Changed stored values or an expired time window can invalidate approval without a source change.
- [x] #6 Missing values, failed calculations and invariant violations stay visible and repairable after saving.
- [x] #7 Rejection preserves all authored files and leaves no pending write that sync could finish.
- [x] #8 Fresh sync after publication reproduces the checked identities, values and references.
- [x] #9 The fast gate changes each input before publication through both callers and permits unrelated edits.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 The final summary records the maintainer's passing manual run of the full suite (just check) after the last fix
      when the AGENTS.md verification gate requires Cargo. For prose or planning changes only, the documentation checks
      passed.
- [x] #2 Changed Markdown is formatted with rumdl
- [x] #3 README and specs match the new behavior
- [x] #4 OpenSpec change archived in the same PR when the task has one
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Start with the creation checks from TASK-68. Capture each input’s identity and revision at lookup. Include missing
views, reference owners and numbered positions. Share the observations between review and execution. Keep the final
check under the source lock. Have storage consume the validated replacement once and clear rejected intents before
returning.

Exercise direct and approved heading edits on the same fixtures. Prepare the relocation once, evaluate affected owners
and project the result through ardent-eval. Bind review and the final lock check to the complete proposal. Test stale
inputs, recovery and fresh sync in the fast gate.

Address the seven PR review findings. Test changes during final validation, destination anchors, deleted references,
view-backed rules and unrelated numbered paths. Bound preview text and index affected nodes once per document. Repeat
the timed fast gate and verify the CLI with temporary projects.

Reproduce the second review’s seven cases. Derive proposed children, view destinations and newly live references using
sync rules. Bind both ends of a move, recheck foreign ownership and format support, and share the final view scan with
numbered positions. Check the clock after slow reads. Run the timed fast gate and repeat the CLI cases.

Address all nine findings in the third review. Verify format revisions and ownership of foreign assignments. Resolve
stale anchors before checking collisions. Include moves, newly supplied nodes and the resulting views in approval. Check
writer and reader limits, preserve changes across the last scan and publication, and batch sorted moves. Test
clock-dependent reads and replay each CLI case after the timed fast gate.

Address the fourth review’s six cases. Track format ownership for precondition reads. Recheck projected children when
definitions change. Share fingerprint recovery between preview and sync, and validate both intermediate and merged views
including metadata. Batch compatible moves into existing views using the current recovery records. Exercise each case
through tests and the CLI, then verify the documentation and timed fast gate.

Reopen the architectural work before TASK-70. Extract one view reconciliation plan for heading changes and normal sync.
Resolve entry destinations and metadata once and use the exact planned writes, moves and results. Carry observations
from source, assignment and reference lookups. Make validation transfer ownership of the complete publication to
storage. Preserve the existing recovery formats and direct repair policy. Retain the regression suite, compare planned
views and fresh sync, and test that validation and refresh cannot silently substitute other changes.

Address all eight review findings before TASK-70. Use current project matches, view plugin checks and declaration
recovery in the prepared result. Bind duplicate ID decisions to approval, leave unrelated conflicts alone and reuse
generated metadata across hosted steps. Group moves by destination and source so one batch retains bounded copies.
Recheck the CLI cases, hosted plan execution, storage limits and recovery, then time the fast gate.

Reproduce the backlink change after a heading move with direct and approved actions. Give one in-memory engine ownership
of view resolution, validation, normalization, ID assignment, moves and convergence. Pass its final state to review and
publish only prepared writes. Preserve the existing recovery protocol and sync error isolation. Compare saved views to a
fresh sync and run the timed fast gate.

Keep resolved destinations for indirect edits. Reproduce ID ordering during approval, limit plugin failures and
revisions to the relevant effects, and show field changes alongside references. Add CLI regressions for all five review
findings. Check approval, fresh sync, storage limits and recovery, then run the timed fast gate and documentation
checks.

Give reconciliation one typed result for changed entries, backlink dependencies and protected file revisions. Drive
diagnostics, review, approval and publication from that result. Compare direct and reviewed edits with the same
unrelated failure in a shared or separate file, a failure actually read and a concurrent edit. Run the timed fast gate
and documentation checks.

Cover restored destination links, changes to generated IDs and order, and duplicates on unrelated entries. Separate
logical effects from writes, restrict duplicate repair to relevant IDs and bind approval to the settled layout. Merge
the overlapping conflict scenarios. Run the timed fast gate, reproduce the review cases and assess whether any caller
still decides scope or approval independently.

Include the entries supplying observed backlinks in duplicate ID repair and check the resulting order again. Bind the
original winning entry position and anchor to approval. Show both entries in the warning. Test direct and reviewed
renames, fresh sync, owner changes within a file and unrelated duplicates.

Represent each affected entry once using its original location, resolved destination, final contents and reason. Use
those records to reconcile observed backlinks, describe metadata writes and bind all preserved ID owners to approval.
Cover stale references, misplaced entries, missing metadata and competing preserved owners across preview, publication
and fresh sync.

Resolve candidate anchors, references and plugin fields against the same available outlines as sync. Use the resulting
entries and the actual backlink reads to select the rename's publication scope. Verify direct and approved renames with
external moves, retargeted references, plugin-derived links, changed approvals, unrelated stale entries and a cache-free
sync.

Use the same definition of an edit for review and validation. Preserve the backlink reads that justify a move when the
resulting order leaves a reader unchanged. Load foreign outlines for affected entries even when no view plugin runs.
Reproduce each case through the CLI, run the timed fast gate and review which module owns each decision.

Consolidate heading participation in reconciliation. Use the same live destinations and stored entries to request
outlines and select direct edits. Record each entry’s owner and review effect when selecting it. Keep ordering reads
only when the proposed view differs from the resolved result. Test recovered owners, already correct readers and
unresolved local markers in the fast gate and temporary CLI projects.

Use recovered node paths to check owners when an external edit moved a child. Select indirect writes from field
differences and failed checks while keeping reads that preserve backlink order. Load outlines for current markers and
recoverable references. Verify deleted markers, declaration recovery and stale backlink removal separately.

Use authored markers to relocate links. Retire stale backlinks to the new heading during reconciliation. Compare plugin
results on the same input after resolving references. Cover obsolete links, unrelated repairs and ambiguous declaration
recovery in the fast gate.

Persist the validated heading replacements before publishing source. Use one writer for normal completion and recovery,
retain old receipts, and compare interrupted publication at every write boundary with uninterrupted publication.

Address the six recovery review findings. Preserve whole-view metadata, verify complete receipts, discard unpublished
heading intent, flush removals on replay, identify failing paths and reuse the checked YAML. Test each boundary and
repeat the real CLI interruptions.

Keep only the paths and revisions for whole-view moves between checks. Compare the captured original with the published
copy before deleting it. Test replay after a failed directory flush, make the receipt truncation test portable and
repeat the CLI cases for metadata and open-file limits.

Make view removal recoverable at the capture boundary. Persist the original path, file and directory identities and
private location before moving it. Restore interrupted captures before checking publication, keep conflicts recoverable,
and check writes through already-open files. Exercise crash boundaries, retries, concurrent edits and bounded file use.

Give shared view removal the last decision on deletion. Pass current destination checks from sync, move recovery,
workspace transfers and heading rename. Retain the named original until all fallible checks finish. Separate cancelled
capture from missing data. Test late destination edits, missing copies, replacing saves, failed verification and
repeated recovery.

Give view removal the destination revisions for sync, heading renames and transfers. Read each revision and its file
identity together, then recheck all names and change times before deletion. Keep a pending move when one copy of its
entry changes. Test replacing and in-place saves, repeated recovery and manual resolution. Run timed just check-fast and
the documentation checks.

Apply one final check to every irreversible step of a view move. Check destinations inside the locked source replacement
and before a fallback rename. Capture both endpoints, including absence, for recovery and recheck them before clearing a
receipt. Report an ID only when the receipt identifies it. Test late saves, missing views and both receipt orders. Run
the timed fast gate and repeat the three CLI reproductions.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The host supplies verified provider edits and keeps the existing schema 1 recovery record. The executor checks the
current owners and the action, binds the approved file revisions and consumes one authorization under lock. A test
command exercises command eligibility. Direct name edits remain available for repairs. The first cold fast run took
1166.75 s. Grouped compatible packages to share compiler work and left the standalone Markdown checkbox round trip to
the full gate. The terminal checkbox workflow remains in the fast gate.

Before review, just check-fast passed in 409.47 seconds. It covered all 15 heading tests, four compile-fail tests and
the terminal preview. The heading tests compare direct and approved edits, change inputs before publication and check
recovery with a fresh sync. Strict OpenSpec validation passed all 21 items. The maintainer’s full just check and the
OpenSpec archive remain open.

Review fixes cover all seven findings. After evaluating the action under lock, recheck incoming references, assignments,
owner and rule inputs, and the original files. Project reattached entries before publication and reject duplicate
assignments. Keep references on deleted nodes, load stored views for invariants, scope heading approvals to affected
numbered subtrees, summarize long fields and index affected nodes once per document.

After the last review fix, just check-fast passed in 455.12 seconds, including all 23 heading tests, the four
compile-fail tests and terminal preview coverage. No additional exclusions were necessary. The CLI preserved edits made
during validation, reattached orphaned assignments, rejected duplicates and renamed a heading with 1,000 children. All
21 OpenSpec checks passed. The full just check and the archive remain pending.

The second review found seven issues. Check the proposed children and destination references, show both views when a tag
assignment moves and bind both revisions to approval. Recheck foreign owners and new assignments, confirm that the
selected format still tracks the source, then evaluate the preconditions again. The final view scan also verifies
numbered positions. An initial fast run passed in 488.68 seconds. Additional CLI checks found a missing diagnostic on a
newly supplied child and a foreign assignment that appeared during validation. Added regression coverage for both.

After the last fix, just check-fast passed in 484.92 seconds. It ran all 28 heading tests, four compile-fail tests and
the terminal preview test. The CLI showed the same child error before and after sync and rejected stale approvals.
External changes to assignments, source ownership, ignore rules and the installed format stopped the staged rename. With
1,800 other entries, the time window closed after staging. Ardent left the source unchanged and cleared the receipt.
Strict OpenSpec validation passed all 21 items. The maintainer’s full just check and the archive remain pending.

The third review found nine issues. Ardent now rechecks format package revisions and tracking for foreign owners.
Approval covers resulting views, supplied children and both files when an anchor changes path and file together. Resolve
stale anchors before checking duplicate assignments. Check view revisions before the source write and during refresh.
Check the merged view against the writer and reader limits. Reject a newly reached input if a time condition changes
during validation. Batch sorted entries moving into empty views.

After the last fix, just check-fast passed in 504.94 seconds, including all 33 heading tests, four compile-fail tests
and terminal preview coverage. No new exclusions were needed. The CLI preserved a concurrent edit and rejected stale
approvals. A fresh attempt succeeded after a time condition changed the inputs. Merged views at 64 MiB and one byte
below saved and synced. One byte over the limit or a YAML parse beyond 250,000 nodes stopped the edit before
publication. With 14,000 sorted entries the debug CLI took 2.97 seconds for a same-file preview and 2.96 seconds across
files. The extra write and read checks cost time on same-file previews. Strict OpenSpec validation passed all 21 items.
The maintainer’s full just check and the archive remain pending.

The fourth review found six issues. Recheck format ownership for files a precondition reads and project the effects
again if the configuration or view inventory changes. Follow stale comments and incoming references by fingerprint in
the edited document. Check the resolved source before moving entries out. Check the merged destination with space for
missing IDs and creation times. Merge entries in order and publish each group with one destination write and one source
write. Keep the existing recovery record per entry.

After the last fix, just check-fast passed in 538.98 seconds. It included 34 heading cases, four compile-fail tests,
terminal preview and grouped recovery. No exclusions changed. Strict OpenSpec validation passed all 21 items. The CLI
rejected both late input changes and stale approvals for recovered comments and references. It rejected a merge above
250,000 YAML nodes after filling timestamps and an intermediate view one byte over 64 MiB. Both adjacent valid cases
saved and synced. Interrupting a 32-entry move and syncing twice preserved each entry exactly once.

With one existing destination entry, the debug CLI moved 300 entries in 3.30 seconds instead of 12.93 and 600 in 6.36
seconds instead of 26.29. The empty destination still took 0.42 seconds for 300. Previewing 14,000 incoming entries took
3.94 seconds for an empty destination and 3.89 for an existing one. Checking the intermediate source adds preview time.
The maintainer’s full just check and the archive remain pending.

Heading edits and standalone sync now share entry resolution and one planner for IDs, creation times, ordering and
moves. The proposal owns the plan. Storage consumes it once after matching the staged source. A reference read selects
the source, provider and assignment revisions captured by that lookup. A successful rename refreshes derived data
without repairing unrelated views. The schema 1 recovery path stays compatible.

The timed just check-fast passed in 546.37 seconds with all 35 heading tests and four compile-fail checks. No exclusions
changed. The new quote case kept the saved ID and creation time through sync and preserved an unrelated view. In
temporary projects the CLI preserved concurrent edits, rejected stale owners and handled both sides of the YAML and
intermediate 64 MiB limits. Two syncs after an interrupted 32-entry move kept one copy per entry. The maintainer’s full
just check and the OpenSpec archive remain pending.

Heading preparation now checks the proposed outlines with enabled view plugins, protects invalid manifests, checks
competing fingerprint matches and recovers declaration references. The planner chooses which entry keeps a duplicate ID
before selecting files to write. Approval covers that decision. A hosted plan reuses its generated IDs and creation
times. Moves retain one merge per destination and one remainder per source with the existing recovery records.

The final timed just check-fast passed in 590.69 seconds, including 41 heading cases and four compile-fail checks. No
new exclusions. Temporary projects passed the CLI checks for stale approvals, provider changes, unrelated edits and both
sides of the YAML and 64 MiB limits. Two syncs recovered interrupted moves of 32 entries from one file and 64 entries
from 64 files without duplicates. With 320 source files supplying one 1 KiB comment each, the debug preview took 0.35
seconds and peaked at 124 MiB, down from 4.31 seconds and 214 MiB. The maintainer’s full just check and the OpenSpec
archive remain pending.

Heading edits and standalone sync now reconcile views in memory before publication. Plugins see the final backlink
order. Comparing the same input before and after the edit includes indirect changes in review and leaves unrelated stale
fields alone. Preserved files still contribute resolved references.

The timed just check-fast passed in 562.59 seconds without new exclusions. All 41 heading cases and 155 sync cases
passed. Direct and approved edits saved the new first backlink summary before a fresh sync. A filename-only lookup
followed the rename and changing the contributing entry invalidated approval. The CLI also passed the ID, concurrent
edit, manifest, YAML and 64 MiB limit checks. After interruptions during moves of 32 and 64 entries, two syncs left one
copy of each entry. Previewing 320 source files took 0.36 seconds and peaked at 123 MiB in the debug CLI. The
maintainer’s full gate and OpenSpec archive remain open.

The rename now keeps the destination of an indirectly affected entry and lists the destination and changed fields in
review. Replaying a missing or duplicate ID repair preserves backlink order. Approval follows the plugin calls that
supply the result, including summaries read through other summaries. A failed summary outside the edit still appears in
sync.

All five review regressions passed. The first just check-fast took 609.07 seconds. The terminal group took 28.79
seconds. The two remaining cross-file Rust rename cases finished last. Moved rust_lsp_rename_across_files and
rust_lsp_renames_the_example_observe_method_across_modules_and_files to the full gate only. The timed rerun took 537.72
seconds with all 41 heading cases and 159 sync cases. Comparing both test lists confirmed only those two exclusions.

All 47 CLI checks passed, including ten identical previews, plugin revision changes, concurrent edits and size limits.
Interrupted moves of 32 and 64 entries recovered without duplicates. The maintainer’s full just check and the OpenSpec
archive remain open.

Reconciliation now returns the changed entries and owners, checked views and publication plan. It traces summary reads
from changed entries and compares failures by original entry and cause through ID assignment and moves. A pre-existing
failure on an unrelated entry can stay in a shared file. Any edit to that file after review still invalidates approval.

The timed fast gate passed in 560.51 seconds and again in 571.43 seconds after the final interface change. All 41 hosted
heading cases, 160 sync cases and four compile-fail checks passed. All 63 extra CLI cases passed, including shared and
separate files, indirect reads and the exact 64 MiB limit. Two syncs recovered interrupted moves from one source and
from 64 sources without duplicates. Previewing 320 source files took 0.36 seconds and peaked at 124 MiB. The
maintainer’s full gate and OpenSpec archive remain pending.

Reconciliation distinguishes effects, replacements and files to recheck. A restored reference now appears in review and
stays under revision checks through refresh even when the file needs no rewrite. Approval covers the final order, IDs
and presence of creation times. The executor checks the same approval before accepting a publication plan. An unrelated
duplicate ID or a summary affected only by a temporary move waits for sync.

The fast gate passed in 555.38, 563.14 and 575.44 seconds. The final run covered 42 hosted heading tests, 164 sync tests
and four compile-fail checks. All 70 extra CLI cases passed. Interrupted moves of 32 and 64 entries recovered without
duplicates. Previewing 320 source files took 0.37 seconds and peaked at 125 MiB. All 21 OpenSpec checks passed.

Review, validation and publication use the engine's result. The remaining split is between receipt recovery for path
rewrites and refresh for the checked view updates. Sync still handles interruptions. The maintainer's full gate and
OpenSpec archive remain open.

Reconciliation now uses the original positions of entries supplying observed backlinks when it assigns and repairs IDs.
It repeats the checks if the set of contributors changes. Approval binds the file, position and anchor of the entry
keeping a duplicate ID. The warning identifies both entries by their original positions and anchors.

The timed fast gate passed in 577.04 seconds with 42 hosted heading tests, 166 sync tests and four compile-fail checks.
All 81 extra CLI cases passed, including fresh sync after direct and approved renames with duplicate IDs, indirect
summary reads, a change of ID ownership within one file and unrelated edits. Interrupted moves of 32 and 64 entries
recovered without duplicates. All 21 OpenSpec checks passed. The maintainer's full gate and OpenSpec archive remain
open.

Reconciliation tracks the original position, destination, final position and reason for each affected entry. It checks
stored and resolved references for every backlink target a plugin reads, including empty results. Review uses the
planned entries to show assigned IDs, creation times and changes of position. It reports every preserved owner of an
affected duplicate ID and binds each identity to approval. Protected owners stay intact and sync reports conflicts that
remain.

The final just check-fast run passed in 587.84 seconds, including 42 hosted heading tests, 168 sync tests and four
compile-fail checks. All 96 temporary CLI cases passed, including missing and orphaned references, misplaced entries,
competing preserved owners and both sides of the view size limits. After interrupted moves of 32 and 64 entries, two
syncs left one copy of each entry. A debug preview of 320 moves took 0.37 seconds and peaked at 125 MiB. All 21 OpenSpec
checks passed. The full gate and archive remain open.

Heading edits and standalone sync now resolve anchors, references and plugin fields against the same available outlines.
The engine selects writes from the resolved entries and checks the result against the view files it will publish. It
follows reads through field checks and summaries. Review retains the stored anchor while validation checks the current
owner after an external move. Unrelated repairs wait for sync.

The timed just check-fast run passed in 590.75 seconds with 42 hosted heading tests, 169 sync tests and four
compile-fail checks. All 109 temporary CLI cases passed. Direct and approved edits of externally moved anchors, renamed
targets and plugin-derived links agreed with cache-free sync. An old approval failed before writing when its contributor
moved. Interrupted moves of 32 and 64 entries recovered without duplicates. The debug preview of 320 moves took 0.37
seconds and peaked at 125 MiB. All 21 OpenSpec checks passed. The full gate and archive remain open.

Review and validation now agree on which entries change. The engine rechecks the reads that require a move even if
restoring backlink order removes the need to update the reader. Affected entries resolve foreign paths with or without a
view plugin. An unrelated anchor that shares a fingerprint stays outside the rename.

The first fast run exposed two regressions in foreign tag ownership and unrelated duplicate IDs. After correcting the
selection rule, just check-fast passed in 569.49 seconds, including 42 hosted heading tests and 172 sync tests. All 109
previous CLI cases and 26 more checks in temporary projects passed. The full gate and archive remain open.

Project-wide field checks still stop a rename when a plugin keeps adding and removing a link on unrelated entries.
Preview and both execution paths preserved all files. Resolving the cycle made the original approval usable again.

Reconciliation now selects entries against real destinations and records each edit, backlink contribution or metadata
change. Recovered contributors use the same owner checks and review details as direct edits. Reads that preserve
backlink order stay in scope only when the temporary result differs from the original and the resolved result. Missing
local markers without fingerprints need no project scan.

The timed just check-fast run passed in 587.53 seconds, including 42 hosted heading tests and 175 sync tests. All 147
temporary CLI checks passed, including the 12 new cases for recovered owners, unrelated providers, stale approval and
local and foreign references. All 21 OpenSpec checks passed. The full gate and archive remain open.

Heading edits now check the recovered owner when another editor moved a child. A changed anchor fingerprint alone leaves
a plugin reader and its providers untouched. Outline loading follows the markers still present in fields and
declarations. The engine retains the stored references for retiring backlinks and for older declarations that lack
fingerprints.

All 29 temporary CLI cases passed, including direct and approved execution, stale approvals, failing providers and local
and foreign references. All 21 OpenSpec checks passed. The first just check-fast run passed in 621.20 seconds. The 448
binary tests took 427.60 seconds. The fast recipe now leaves 20 overlapping property-edit cases and six named creation
previews to just check. Both groups retain representative tests. The rerun passed in 514.39 seconds with all 42 hosted
heading tests and 177 sync tests. The full gate is unchanged and remains pending.

Heading edits now move references with their authored markers and remove stale backlinks to the destination. The engine
uses the original views to recover declaration fingerprints and gives each plugin the same input after reference
recovery. A separate reference repair can wait for sync. Recovery checks the recorded hash for both old and new writes.

The timed just check-fast run passed in 592.96 seconds, including all 42 hosted heading tests and 180 sync tests. All 47
temporary CLI cases passed, including direct and approved edits, competing declaration matches, failing providers and
cache rebuilds. All 21 OpenSpec checks passed. The full gate remains pending.

Heading reconciliation now saves the exact configuration and view replacements in the schema 1 reorder receipt before
source exchange. Execution and recovery use one writer. It verifies intermediate and final hashes, saves arrivals before
removals, and preserves conflicts. Older receipts still use their original path changes. The encoded receipt must fit 64
MiB.

Tests interrupted a seven-write publication at every boundary, including a cycle, a new view and a removal. Stopping
real CLI processes after source exchange preserved the recovered declaration target, all six reviewed IDs, entry order
and backlink summary B after cache rebuilds. All 47 additional CLI cases and 21 strict OpenSpec checks passed.

The first fast run reported 2200.74 seconds across a clock jump and failed on a comma in the test's ID extraction. Fixed
the assertion and left two overlapping declaration deletion cases to the full gate, covering reference metadata pruning
and local deletion with shared fingerprints. The final just check-fast passed in 560.11 seconds, including 43 heading
tests, three publication tests and 180 sync tests. The maintainer's full gate remains open.

Heading recovery now verifies a checksum over the complete plan, reads earlier receipts and discards an abandoned rename
when the original source identity and bytes still match. Publication reuses checked YAML, preserves metadata on
whole-view moves, names failing paths and flushes completed arrivals and removals during replay.

The first fast run failed after 454.44 seconds because a new test compared its unsynced fixture with a view that had
acquired reference metadata. Synced the fixture before simulating the interruption and retained the byte comparison. The
final just check-fast passed in 569.93 seconds, including 44 heading, seven publication and 180 sync tests. No cases
were removed. All 21 strict OpenSpec checks and 47 CLI regression cases passed.

Real CLI interruptions on macOS verified the original edit, complete-plan checks, recovery of earlier receipts, errors
for a directory and an unreadable file, and extended attributes on new destinations. Separate probes verified the 64 MiB
limit, declaration targets, six entry IDs, their order and the backlink summary. The full just check remains with the
maintainer.

Whole-view moves now release each staged copy during preflight. Before deleting the captured original, the writer checks
both revisions and compares their metadata. A conflict preserves the files and recovery record. Tests exercise a failed
directory flush through heading replay and find the truncated replacement by filename across path separators.

The timed just check-fast passed in 566.94 seconds, including 44 heading, eight publication and 180 sync tests. All 47
additional CLI cases and 21 strict OpenSpec checks passed. On macOS, the CLI moved 237, 238 and 257 whole views under a
256-file limit. After interruption it recovered 64 moves under a 64-file limit. Two retries preserved edits to
permissions and extended attributes, including a replacement with identical bytes. Recovery succeeded after resolving
each conflict. Windows was not run locally. The full just check remains with the maintainer.

Before moving a view out of its original directory, the shared removal code now flushes a checksummed record of the file
and both directory identities in private move storage. Sync restores captured views before replay and refuses to
overwrite a newer file. A verification marker distinguishes a finished removal from an unverified disappearance. Unix
checks also protect saves through an already-open file during verification.

The timed just check-fast passed in 560.02 seconds, including five new recovery tests, 44 heading tests, eight
publication tests and 180 sync tests. All 21 strict OpenSpec checks and 47 additional CLI cases passed. On macOS, five
process-kill cases recovered after cache removal. Seven concurrent saves through an open file survived. Repeated sync
preserved the changed permissions in the original reproduction. The CLI moved 257 views under a 256-file limit and
recovered 64 moves under a 64-file limit. Windows was not run locally. The full just check remains with the maintainer.

The shared view removal code now keeps the original named until it checks the saved file, flushes the marker, checks the
destinations and rules out competing writes. Ordinary sync and recovery use the same destination revisions. Heading
moves compare the metadata again after the marker. Workspace transfers also run their receiver checks at this point. An
unused record no longer blocks sync after an editor replaces the original. Recovery still accepts older late-edit files.

The timed just check-fast passed in 576.35 seconds, including eight removal tests, ten publication tests, 44 heading
tests and 180 sync tests. All 21 strict OpenSpec checks and 47 additional CLI cases passed. On macOS the CLI preserved
the original through competing destination saves and deletions, a write through an open file after the marker and a
failed restoration in a read-only directory. Five interruption cases recovered without the cache. A simulated
storage-full error restored the same file. The CLI moved 257 views under a 256-file limit and recovered 64 under a
64-file limit. Windows and physical disk exhaustion were not tested. The full just check remains with the maintainer.

View removal now reads the expected destinations itself. After reading them all, it reopens each path and compares its
file identity, size and change time with the file it read. Sync, heading renames and workspace transfers supply the
expected revisions. Recovery keeps conflicting copies and the receipt until the reader resolves the edit. The record
format is unchanged.

The timed just check-fast passed in 550.15 seconds, including 28 view file tests, 44 heading tests, ten publication
tests and 180 sync tests. All 21 strict OpenSpec checks passed. On macOS, ten replacements and six same-size edits while
verification was paused preserved both versions. Three cases with edits to either or both copies kept the ID through
three cold retries and two syncs after resolution. In a separate timed run one save overlapped deletion and sync
succeeded. An editor can still overwrite a moved entry after the last check. Windows was not tested. The full just check
remains with the maintainer.

Source replacement, deletion and receipt cleanup now check the files that authorize each step after the last expensive
read. The writer repeats both file checks before a fallback rename and consumes action authorization once. Sync and
recovery check both paths, including absence, before clearing a move receipt. When neither copy matches the receipt,
sync names both views without guessing an entry ID. The guide and sync spec record this rule. The receipt format is
unchanged.

The timed just check-fast passed in 574.16 seconds. After adding a source recheck after each destination read, it passed
in 636.10 seconds. The sync and plugin suites took 71.11 and 26.53 seconds. Their last cases both repeated plugin
installation and refresh checks. Left YAML installation at both scopes and the project refresh dependency graph case to
just check. Both passed before the change. Comparing the test lists confirmed only those two exclusions. The full gate
is unchanged.

The final just check-fast passed in 557.60 seconds, including 44 heading, 32 view file, ten source replacement and 179
sync cases. All 21 strict OpenSpec checks and 37 macOS CLI cases passed. These covered saves on both sides of partial
moves, retries without a cache, ambiguous receipts, the 64 MiB limit and recovery after interrupted removals. Two late
saves missed the pending receipt and were repeated earlier. The tests simulated an unsupported exchange. A save after
the last check can still race publication. Windows was not tested. The full just check remains with the maintainer.

Clippy caught an indirect error assertion in the heading assignment test. Switched it to expect_err and kept the
expected message and file checks. The timed just check-fast passed in 519.90 seconds. A sandboxed full run hit a macOS
permission error in the example Rust rename. The full suite then passed outside the sandbox with the same three workers
and unchanged tests. All 20 OpenSpec tasks are complete. The archive adds eight requirements and 95 scenarios across
four specs.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Direct and reviewed Markdown heading renames now check one proposal for the source, stored values, assignments,
declarations and references. The executor rechecks permissions, preconditions and observed inputs under lock before it
authorizes one write. Direct property edits remain available for repairs. Sync can resume interrupted moves and preserve
conflicting edits.

On 2026-12-28 the maintainer delegated the full gate. After the last fix, `RUST_TEST_THREADS=3 just check` passed on
macOS in 15 minutes 10 seconds. Formatting, Clippy, the workspace build, 2,020 workspace tests, 11 recipe tests and 48
computed guest tests passed. The workspace listed 29 ignored tests. The separate guest suite passed all 270 tests,
including the computed tests. All three packaging tests passed. Strict OpenSpec validation passed for 21 items before
archive and 20 afterward.
<!-- SECTION:FINAL_SUMMARY:END -->
