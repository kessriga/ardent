# Design

## Context

`Selection::commit_reviewed` already serves direct and reviewed source edits. For a heading rename, `prepare_property`
verifies the format plugin's edit and maps the old node paths to the new ones. The approval digest covers the source and
path mapping. The position check covers numbered paths. Neither captures a new reference to `notes.md#Plan` in another
view.

Hosted review can project changes through `Rewritten::reorder`. Storage discovers the files again in
`views::reorder::stage`, then `Receipt::finish` reconstructs their replacements. Under the source lock,
`PreparedEdit::authorize_publication` rechecks the receipt's original files. Only creation also rechecks the current
rules. Extending the digest alone would leave that gap open.

## Goals / Non-Goals

Give one executor enough information to decide whether the action may start and exactly what storage may publish. Keep
the decision testable with supplied data and a fixed clock. Follow phase 5 of Backlog DOC-3 and the action boundary in
DOC-4. Keep the existing discovery, editing and review interfaces. Leave general writer migration and multi-step
scheduling to TASK-70.

## Decisions

### Give the executor ownership of one proposal

Start at the common preparation path in `ardent-cli`. Once both callers use it, extract the decision and its types into
`ardent-actions`. Dependencies point from the consumer to the dependency.

```text
ardent-cli  -> ardent-actions -> ardent-eval -> ardent-core
ardent-actions -> ardent-core
ardent-cli  -> ardent-format
ardent-tui  -> ardent-core
```

- `ardent-core` keeps the typed request, node paths, views, declarations and public preview. It needs no terminal or
  plugin runtime.
- `ardent-cli` supplies live inputs, provider offers and verified candidate bytes. Its project adapter owns locks, file
  access, serialization, staging and recovery. `ardent-execution` continues to run callbacks and cancellation.
- `ardent-actions` owns the proposal, its required observations, the decision and the single-use `ValidatedChange`. It
  asks `ardent-eval` for current and projected values, rule results and diagnostics. Only the executor can create a
  validated change. It has no public constructor, clone or deserialization path.

Backlog decisions 1 and 10 define path, fingerprint and sibling identity. Decisions 2 and 4 govern sync and storage.
Decisions 8 and 12 keep provider execution separate from the host's authority to publish. Decision 13 governs formula
reads.

### Prepare all effects together

Bind the original receiver, qualified property, typed argument, action and granting declarations. Check the effective
grant, instance restrictions, provider offer and explicit preconditions on the current receiver. Verify the requested
source range and rescan the candidate. Keep the original and resulting identities of the heading, descendants and
displaced siblings. A heading rename permits no deletion.

Use the existing `Relocation` rules once per preparation to derive changed view entries and configuration from the same
snapshot. Follow anchors, tag assignments, stored values, restrictions, reference fields, inline markers and declaration
references. Preserve fixed strings and formula text. Resolve the proposed state with those changes overlaid on unchanged
inputs. In a projected step, use the data and revisions supplied by earlier steps.

Recover local tag assignments by fingerprint and follow moved parents as sync does. Compose the proposed outline with
the children those assignments supply. Resolve exact links first. When a missing path has a possible fingerprint match
in the proposed outline, check all tracked outlines for competing matches. Include stored declaration references in that
check. Give enabled view plugins the proposed outlines and backlinks when they normalize fields. Preserve views with
invalid manifests and reject a rename that would change one.

Use one in-memory engine to resolve the project before deciding what a heading edit will publish. When all outlines are
available, a rename uses the same fingerprint matches as sync for anchors and references in every file. The engine
selects entries whose stored paths changed or refer to a node in the proposed subtree. Use that selection to load other
outlines for foreign paths, including inline markers, and for missing local paths with stored fingerprints. A missing
local marker alone needs no search. Move saved references with markers still present in fields and declarations. Leave
untouched entries as stored. If a removed marker has a saved reference to the proposed destination, include its removal
in review so the backlink index agrees with a fresh sync.

Use the original views to recover older declarations that lack their own fingerprints. Map their saved paths to the
proposed names and require one agreed fingerprint and one matching node across the project. Carry the checked references
from outline selection into the declaration repair. A matching fingerprint alone leaves an unrelated anchor from another
file for standalone sync. Use staged source bytes for quotes.

When view plugins run, resolve all entries, including their destinations, IDs, field values and references. A plugin can
create the first link to a target when it normalizes a field. Selecting entries any earlier can hide that link.
Standalone sync can publish the resulting project plan. A heading edit uses the resolved entries to prepare a smaller
set of writes. Only ID assignments and creation times in those writes carry over to later hosted steps.

Keep the stored anchor for review. Determine ownership after fingerprint recovery. For entries in the proposed subtree,
the action checks the current heading and its existing descendants before the edit. A stored child path can already be
obsolete when the parent changes name. For entries recovered outside the subtree, check the owner at the recovered node
path. Apply these rules to every rewritten entry, including ones that supply backlinks. Show the old and recovered node
paths together in review.

A reference can become live at the destination with no change to its stored path, status or fingerprint. Include that
effect and its owner in review. Plan a file replacement only when storage needs one. Check the revision of the view
again before the source exchange and during refresh, even if its contents can stay as they are.

Keep the original file and position of each entry when deciding ID ownership. Reserve IDs on preserved entries first.
For a rename, check the IDs of changed entries and entries that supply the backlinks they read, including reads through
another summary. Record each target the plugin looks up, even if it gets an empty list. Match these targets against both
stored and resolved references. This finds links missing from the stored list and removes links that the fields no
longer contain. Use each contributor's resolved references and destination in the next round. Repeat until the reads,
contents and order agree.

Reserve every existing ID when assigning new ones. Use the schema's file order to decide which entry keeps a duplicate
ID. When several preserved entries share an affected ID, report the remaining conflict and leave their IDs intact. Bind
the repair and every owner's original file, position and anchor to approval. Guard those files through refresh. Reuse
generated IDs and creation times across reconciliation rounds and across review, preflight and execution of a hosted
plan. A separate CLI process can replay an ID repair from the original view path, file revision and entry position. Use
them to seed the ID generator and reserve each result against all existing IDs. This keeps the order of arrivals stable
between preview and execution. Independent previews can still allocate fresh creation times.

For a heading edit, overlay the planned writes on the stored views and give the plugins that snapshot. Compare each
plugin's result in the original and proposed projects using the same fields after reference recovery. When that result
changes, include the reader if the check fails or the final fields differ from that input. An unrelated reference repair
or a stale anchor fingerprint alone leaves it out. Include indirect changes in review. Recheck each contributor's
resolved fields against the entries that will reach disk. Follow reads from both field checks and summaries. If the
required entries change, select again from the resolved project. When the proposed result differs from both the original
and the fully resolved result, retain the reads that expose the temporary backlink order. Keep checking those reads even
if a move restores the original order and the reader needs no write. A reader that already produces the resolved result
needs no such move. Validate every entry the rename rewrites, including one that stops contributing a backlink. Leave
unrelated stale fields and locations for standalone sync.

The reconciliation engine decides which entries change, which summaries they read and which files publication will
replace. Key each affected entry by original file and position. Record its role as an edit, a backlink contributor or a
metadata change. For each edit, record the owner to check and the effect to show in review. Use the destination and
final position to read the exact entry publication will save. Report ID assignments, creation times and changes of
position even on entries whose fields stay the same. A change to metadata alone leaves an unrelated summary outside the
set the rename must validate. Use the original identity to compare summary failures with the original project. Report
new failures and any failure on a changed entry or a summary it reads, directly or through another summary. Standalone
sync still reports an existing error on an unrelated entry in the same file.

Use the engine's result for owner checks, review, approval and publication. Calculate approval after validation and
moves settle. Include the logical changes, contributing plugin revisions, original file revisions, absent destinations
and the final entries in publication order. Bind each assigned ID and whether each entry has a creation time. The
original file revision covers authored timestamps. Independent previews can supply different generated timestamps. A
shared file that will be replaced requires a fresh preview if any entry in it changes. Loading a plugin to check an
unrelated entry does not bind it to the rename.

When attaching the publication plan to the review, the executor checks the staged replacements and the engine's
approval. Identical path rewrites can lead to different final view contents.

If a plugin changes a field or an entry's validity, plan again from the original slots with those results. Allow up to
32 rounds to resolve the project and up to 32 rounds to settle the dependencies of a heading edit. Reject a plan that
fails to settle or cannot reproduce the resolved fields. Review and storage consume the settled plan.

Group moves that share a source or destination. Merge arriving entries in ID order without reordering existing entries.
Check each intermediate view, each final view and the resulting assignments before publication. Keep one merged view per
destination and one remainder per source. Save all arrivals in the group before removing originals. Verify the
destinations again before saving each remainder. A heading rename records the whole group in its reorder receipt.
Standalone sync keeps its existing per-entry receipts.

Evaluate every affected node at its proposed path, including children that a reattached tag introduces. Bind the
resulting node paths, both original file revisions and the projected view contents to review. Record an absent
destination. If the configuration or view inventory changes during validation, project the effects again from the
current inputs. Require the same destinations, view contents and replacements. Record the final configuration and view
bytes before changing the source. A view rewrite can remove the only fingerprint that recovered a declaration.
Allocating entry IDs again can also change the order of backlinks and the summaries they supply.

Retained entries on deleted nodes can contain references that need rewriting. They have no live owner to validate. Load
stored view values for current and projected owners even when no action declares a precondition. Index each document
once to find the affected nodes.

Derive the review notes, proposed values and staged replacements from this proposal. The CLI and hosted review already
carry notes. The terminal property preview in `ardent-tui` must display them alongside the diff. A summary can group
references by owner and file. Approval still binds each individual effect.

### Separate commands from direct property edits

The host knows whether a command requested the action. Carry that identity from dispatch through review and execution.
Bind it to the approval. A caller cannot turn a command into a direct edit by changing a request flag. In particular,
`action run` with `set-property name` and an Inspector edit of `system.root.name` are both property edits. Supplying a
digest changes the review path only. Markdown has no separate built-in rename command. Exercise the command case with a
test command that submits the same action.

For a command, check the current target and each existing owner identified by the proposed changes, including nodes
whose paths change and owners of rewritten references. Resolve the owner of a view entry through its original anchor.
Check each owner once per validation. An existing error on a reference owner blocks a command that rewrites the
reference. An error on an untouched neighbor in the same file leaves it available. If Ardent cannot establish ownership
safely, reject the action.

Use current errors from `ardent-eval`. A project-wide error count would block unrelated work. A direct edit of any
writable property can leave existing errors or introduce new ones. Requiring the edit to clear an error would prevent
repairs that need several steps. Both paths enforce the underlying action's permissions, typed inputs and preconditions.
Report missing requirements, failed calculations and invariant violations on the resulting entities after saving.

### Distinguish an observed revision from a reason to require fresh review

Extend the creation checks in `PreparedCreation` and `ReviewedReferences`. Record identity and revision at lookup,
including absence, provider and catalog revisions, original reference owners and numbered positions. Retain the
references that `predicates::check` reports for the actual invocation. Loading possible values or skipping a branch does
not count as reading them. A stale structure requires checking the current tracked source for a matching owner.

| Input | Check immediately before publication |
| --- | --- |
| Source, view or configuration file to replace | Require the original revision of the entire file. A change to a different entry in it also conflicts. |
| Incoming references and assignments | Recheck membership, including newly created files and previously absent views. Compare original owners and target identities, including unnumbered paths. |
| Input used only for a rule | Recheck tracking and the format package for each source the rule read. Reread changed data and rerun the rule. Keep approval if the same edit, identities and permissions still hold. |
| Clock | Read the clock again after checking the files. Stop if a rule fails or now reads an unchecked input. |
| Unrelated edit | Preserve it. Reading a directory to find references does not make every file a replacement target. |

Keep all observations with the proposal. Bind the review digest to the request, invocation, identities, affected owners,
complete effects and original replacement revisions. Hashing the whole project would reject unrelated edits. Release
locks during interaction. A later CLI process can prepare afresh and compare the digest without saving a preview to
disk. The current attempt must use its own recorded reads through publication. If a changed read requires a different
proposal, stop. A reviewed caller needs fresh approval and a direct caller can submit a new request.

### Consume the checked change under lock

Stage the exact source, views and configuration from the proposal and verify the original bytes. Flush the reorder
receipt before replacing the source. Use the existing callback in `publish_project_checked` under the project and source
locks for the final checks. Recheck observations, current support, grants, restrictions, arguments, structural evidence,
command eligibility and preconditions. Bind numbered positions to the affected subtrees and the targets the rules read.
Use one scan for the final position and incoming reference checks. Recheck the selected file and foreign owners against
current ignore rules and the format package revisions, including their manifests. If a matching fingerprint required
checking a foreign assignment, verify its source and tag view. Check new and changed tag views from that scan for
assignments whose owners disappeared. After checking the original files and rule inputs, evaluate the preconditions with
the current clock before the source exchange. Recheck the receipt and each original revision, including absent
destinations and views that need no rewrite. The immediate refresh checks the final view revisions and rebuilds derived
data. A later standalone sync can make unrelated repairs.

Bind source and tag revisions, format ownership and absence where the host looks up each input. A reference read selects
the evidence saved with that target. The caller must not look up a second provider to describe an earlier read.

The proposal owns the resolved changes and observations. Pass that payload through the validated change by value to
storage for one publication. The staged source must match before storage receives the remaining writes. A source hash
alone cannot authorize an independent set of view changes. The existing private `ValidatedChange` in
`source_insertion/replacement.rs` protects a single file exchange. Keep that safeguard below the action decision.

Use the same publication plan for execution and recovery. Reconciliation supplies each original revision or absence, the
exact replacement or removal, and the destinations that must receive entries before a source view loses them. For a view
that both sends and receives entries, record its intermediate contents with all arrivals present. Reuse the YAML that
reconciliation checked. Include the source revisions, identities, paths and complete replacement map in one checksum so
dropping a whole file from the end of the record invalidates it. Check that the receipt fits the 64 MiB limit and that
reading it back preserves the plan. Fail before source exchange if either check fails.

If the source still has its original identity and contents, discard the abandoned heading rename even if a view changed.
After the source lands, preserve the receipt until every target matches its final revision. Check all targets for
conflicts before resuming and name the file on failure. Accept only the original, recorded intermediate or final
contents. Preserve external edits and the receipt on conflict. An expired window cannot undo an action that started.
Report a later sync failure as a committed edit with a refresh error.

When a whole view moves to a new file, check and release one staged copy at a time. Keep only the paths and revisions
between checks. Stage each destination with the original metadata as it is written. Flush arrivals before removing the
originals. Check both revisions and compare the metadata on the captured original and its destination before deleting
the original. Restore it on a mismatch. On replay, check existing copies before making more changes. Flush the parent of
an already published file or the nearest surviving parent of a removal before clearing the receipt.

The project lock allows one view removal at a time. Before moving a view into private storage, flush a small record in
`.ardent/.workspace-moves/`. This keeps the cost of each removal independent of the size of the heading plan. Record the
view path, the private path and the identities of the file and both directories. Flush both directories after the move.

Sync, heading renames and workspace transfers supply the destination revisions that allow removal. After verifying the
captured file and flushing its marker, removal reads each destination through one open file. It checks the contents and,
for whole views, compares access rules and extended metadata with the original. It records the file identity, size and
change time from the handle that supplied the bytes. On Windows it uses the last write time. It releases each handle
before reading the next destination.

After all reads, removal reopens each destination by name and checks those observations. It also checks the source path
and the captured file before deletion. On failure it restores the same file without copying its bytes. An editor that
saves after the last check of a path can still race the deletion.

Apply the same rule to a partial move. Lock the source, verify it and finish hashing it before reading the destinations.
Recheck the destinations and the source by name after the last read. If the filesystem cannot exchange two files, verify
the candidate and source again, then repeat these checks before the fallback rename. Consume action authorization only
once.

Before clearing a move receipt, check both paths again, including any expected absence. Recovery uses the file
identities and revisions it read when deciding whether it needed to write. After a write, check the published revision
at the changed path. A batch can share the final read of a view across receipts. Check the two paths again for each
receipt.

Match the move receipt against either copy before repairing duplicate IDs. If the other copy has the same ID and
different contents, preserve both and report the conflict. If neither copy matches the receipt, its digest alone cannot
identify the original entry. Name both views without guessing which shared ID belongs to this receipt. Keep the receipt
while the views share an ID. Leave unrelated views available for sync.

Before replaying any plan, restore a captured view to its recorded parent without overwriting an occupied path. Verify
the file and directory identities first. If the private copy and the original are both missing, require evidence that
verification finished. Flush the restored or completed removal before clearing its record. Replay then applies the usual
revision and metadata checks, including any edits made while the view was in private storage.

If capture fails before the move, discard its unused record only after checking that the recorded directory is empty. An
editor may replace the view between recording and capture. On restart, if private storage is empty and the source path
holds a regular file, leave that file alone and let the pending plan check its contents. Continue to recover late edits
saved by earlier versions.

## Risks / Trade-offs

- **An incoming reference appears after the initial search.** Recheck the relevant matches under lock. A cached backlink
  list alone cannot establish absence.
- **An external editor ignores Ardent's locks.** Retain per-file revision and exchange checks. If a conflict occurs
  after the first write, preserve the editor's bytes and recovery evidence. Several file replacements cannot become
  visible simultaneously.
- **Review and execution diverge.** Compare both paths with fresh sync on the same fixtures, including an invalid
  reference owner, repeated names and a repaired calculation.

## Migration Plan

Exercise the new preparation path beside the existing one in tests without publishing twice. Switch the project heading
edit and its review callers together. Require fresh preview for older digests. Keep reading schema 1 receipts that
describe only path rewrites. A new heading receipt adds a `heading` field that earlier readers reject. Finish pending
renames with the current version before rolling back.
