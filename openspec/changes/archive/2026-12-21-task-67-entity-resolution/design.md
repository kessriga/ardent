# Design

## Context

[The proposal](proposal.md) covers phase 3 of Backlog DOC-3. TASK-40 supplies prototype traversal, typed contributions
and origins. TASK-64 already shares a terminal document between required calculations and invariants in
`sync/views/requirements.rs`. Plain scalars have a separate shortcut. Node rules use the document's rows and
`empty_strings`, while tag rules build their own input map. The Inspector also looks up tag values independently.

`ardent-cli` currently stores one project signature and a warning list in `.ardent/cache/verified/views/project.yaml`. A
matching signature skips evaluation. One changed structure invalidates the whole result. View plugins can read other
outlines and backlinks through the host in `sync/views/context.rs`.

## Goals / Non-Goals

A caller with an outline, declarations and supplied facts can evaluate a file in memory. A caller with only a tag
catalog and the necessary providers can evaluate a tag without inventing an outline. A fresh evaluation supplies the
expected result for each incremental test.

Keep discovery, source validation, anchor resolution, permissions, publication and recovery with their current owners.
Leave expression analysis and tracking dependencies between individual properties to later work.

## Decisions

### Resolve once before rendering

Dependency arrows point from each consumer to its dependencies.

```text
ardent-cli    -> ardent-eval, ardent-tui and existing adapters
ardent-eval   -> ardent-core, ardent-format, ardent-source
ardent-tui    -> ardent-core, ardent-source
ardent-core   -> ardent-model
```

- `ardent-core` owns the shared read-only property result and its Ardent identifiers. Reuse the TASK-40 contribution and
  origin semantics with the existing Ardent value adapters. Keep the declaring owner, first direct contributor and
  actual value sources distinct. For a calculated result, identify the formula or provider as its source and keep the
  receiver's local contribution available separately. A new model catalog per receiver would repeat the same traversal
  and allocation.
- `ardent-eval` owns the in-memory evaluation inputs, file and tag resolution, formula ordering and rule evaluation.
  Extract these from `browse/properties.rs` and `browse/computed/`. Accept prepared source facts, ordered outline
  relationships, tag assignments, local declarations, stored entries and provider results or errors. The host supplies
  bounded execution through `ardent-format` (decisions 8 and 11).
- `ardent-cli` collects and verifies those inputs for each current or proposed revision. It supplies resolved results to
  `ardent-tui`, which owns Inspector formatting, grouping, selection and edit controls. Removing the terminal dependency
  alone would still leave rules sensitive to display changes if the evaluator read formatted rows.

Use receiver identity and qualified declaration for lookup. Bind short names in the declaring owner's scope, then read
the receiver's value. If the scope leaves a short name unbound, use it only when one declaration on the receiver
matches. Otherwise require the qualified name. Preserve node-local identities and individual view entry IDs. Keep
repeated entries available through the raw view data. A typed read with multiple supplying entries reports the
ambiguity.

| Question | Representation and consequence |
| --- | --- |
| What did the receiver supply? | Omission, explicit clear or a typed contribution. A clear masks replacement and adds no union items. |
| What applies? | A typed value, successful absence or a failure with its cause. A successful `null` supplies no default. |
| Is the requirement met? | Check the effective value separately. Empty text and lists are present but fail required checks. Valid zero and false pass. |

Apply a named child default after the child's prototypes and before its local contribution. An empty Tag or Reference
default clears the selection. Parse each formula result once. Use the typed value for dependent formulas, rules and
requirements. Templates check that each input has a single valid value before interpolating its original text. A
declaration named `name` binds `node.properties.name` in its scope. The template variable `$name` always reads
`system.root.name`.

For creation and requirement edits, `ardent-eval` checks each unanswered writable field whose formula lacks an operand
or returns an empty value. The runtime tries a non-null contribution with unknown contents. It returns a result, a
failure or a signal that it needs the actual answer. The evaluator checks concrete results against the same type,
permitted values and emptiness rules used for a save. Only ordinary evaluation supplies the published value.

`ardent-eval` tells the host when inline formulas, `computed` declarations or node-local properties need project
reference targets. The host supplies node paths and their tags for each revision. Before checking a source action,
replace all edited outlines and their tag assignments together. When the targets change, compare required calculations
and invariants on project tags and in every tracked file against the previous revision. A tag can lose a target even
when no node uses it. The runtime distinguishes a missing node input from an invalid calculation on the tag.

Check each calculated reference, including each list item, against the proposed targets. An authored answer must select
a target that already exists. An empty set of eligible answers still allows a formula to supply a result. For example,
the first heading in the project can refer to itself.

If the runtime needs the actual answer, try both Boolean values or up to 16 eligible scalar choices. Count only answers
that the draft accepts, after filtering empty required values and unavailable targets. Stop at the first valid result.
List choices restrict items and cannot enumerate the possible lists. Keep the question available when the domain is
larger, open or the analysis runs out of fuel. Reuse a separate interpreter per formula and charge all attempts to the
document's analysis budget. A trap there leaves ordinary evaluation intact.

Declaration checks cover all branches. For each new node, the evaluator follows the validated dependencies in order. The
runtime records which properties the formula reads, including reads before an error and reads that occur only when the
input analysis supplies a value. The evaluator defers a calculation only if it reads a property that awaits an answer.
It reports independent failures before returning questions. A pending tag selection can change the declarations, so the
evaluator waits for that choice before checking the proposed tag. If a field has no eligible answers, request the tag
selection first and recheck the remaining fields. The CLI prepares a new candidate after each set of answers. Preview
and save use the same check. The terminal displays the requested fields.

When a view field contains a string that the YAML reader could mistake for a Boolean, quote it in the view file and the
creation recovery record. Recovery must reconstruct the same typed fields that the draft approved.

Keep the authored tag list separate from tags required by declarations. A view entry that supplies only a description
leaves the list absent. An explicit `tags: []` contributes an empty list.

Read tag metadata and node properties through the same lookup. Evaluate descendants before parents while exposing
children and descendants in outline order. Preserve cycle diagnostics, input limits, independent results and the
existing evaluation budgets. Keep the legacy `computed` conversion for expressions such as `checked == "true"` at the
CEL input boundary. Ordinary typed rules still receive a Boolean. A failed provider cannot pass an absence guard.

### Share a revision within a pass

Check directly affected values, other required calculations and invariants on the same proposed file. An unrelated
existing failure must remain repairable. Resolve requirements once for each distinct base and ordered tag list in that
file. Check local requirements on the entry that declares them. Compile each new expression once during requirement
validation. Reuse compatible compiled programs across files with fresh evaluation budgets. Evaluate tag formulas once
for the catalog when a caller needs tag results. Give the catalog its own fuel budget so adding files cannot change tag
results. Check project tag invariants once per catalog revision. Keep current and proposed states separate even if their
source bytes match. A staged view, declaration or change of child order can change the result.

Action discovery can defer unknown arguments. Execution checks current grants, typed arguments and a fresh clock
reading. Invariants examine the complete proposed state. Preserve the existing comparison of failures across moves and
deletions so an unrelated violation cannot block a repair. No writer reads a decision from the sync cache.

### Persist only diagnostic results

Extend the existing schema 1 verification record in `ardent-cli::sync::views::context` with an optional map keyed by
project-relative source path. Each entry holds an input signature and the file's invariant and requirement diagnostics,
including empty results. Keep enough identity to merge diagnostics in full evaluation order. Keep project tag warnings
separate. This gives independent processes a shared result with one atomic write and avoids storing resolved values,
source bytes, actions or preconditions. An in-memory cache alone would lose all reuse when the command exits.

1. Preserve the whole-project signature check for unchanged runs. Change its version marker so previous records trigger
   a full check. Keep package verification, recovery and source freshness checks ahead of reuse.
2. After a project miss, resolve anchors and references and let view moves and normalization settle before comparing
   file inputs (decisions 1 and 2). Keep the exact structure digest already calculated in `scan_files` for each path.
   Include the resolved tag and stored view inputs, named children and ordering. Account for added and removed entries.
3. Include the evaluation version, validation mode, declarations, rules, configuration references and provider revisions
   in every file signature. A shared change can invalidate every file. If a view plugin can observe other files and sync
   cannot bound its dependencies, use full evaluation on a project miss. Omit the per-file record for a file that
   calculates references. Another file can add or remove a target or change its tags. The whole-project signature covers
   those changes.
4. Reuse verified files. Resolve each remaining file once. Merge project warnings, invariant failures and missing
   requirements in their existing order, using their keys before formatting. Drop deleted paths. Rebuild the map from
   the current file set under the project lock with the existing atomic writer (decision 4).
5. Verify a checksum over the project signature, warnings and per-file records before reusing any diagnostics. Treat
   missing, damaged or incompatible records as cache misses. An incomplete discovery, unreadable input or uncertain
   dependency cannot establish a hit. Retain diagnostics for readable files and preserve error reporting. Never publish
   a partial or interrupted evaluation as a complete result. Keep existing path and symbolic link checks.
6. When the browser refreshes structures without checking diagnostics, retain the previous results for surviving files.
   The next sync must verify their original signatures against current inputs before reuse.

### Preserve writer boundaries

Source actions, workspace actions, Inspector edits and declaration changes supply their proposed outlines, views or
definitions to one validator in `sync::validation`. The validator checks changed files against the proposed reference
targets. When the targets or definitions change, it also checks project tag invariants and all other tracked files. Each
revision reuses compatible compiled programs across files. Each file gets its own inputs and execution budget.

For a catalog change, build each revision from the source scan. Apply that revision's definitions and tag assignments
before collecting reference targets. Only `@tags.yaml` supplies assignments. Other views can share the anchor. A tag
deletion can remove a named child even when its parent and the source bytes stay the same.

Check declaration restrictions against both saved values and required calculations, even when the project has no
invariants. Recheck integer bounds against saved values, including detached and orphaned entries, before publication.
When a tag loses a provider, use the same resolved file to check stored requirements, calculations and invariants.

The validator compares a failed calculation or invariant with its previous result. An unrelated failure that persists
across the edit can wait for a separate repair. The edited node must satisfy its invariants, and a direct input to a
required formula must produce a valid result. A single-source preview checks the draft node after collecting the answers
it needs.

The following paths in `ardent-cli` consume current or proposed facts. Keep their first durable record, first authored
write and recovery path intact (decision 12). Exercise direct calls as well as reviewed edits.

| Path | Checks and affected entities | Publication and recovery |
| --- | --- | --- |
| `sync/actions.rs` | Check the selected node, source candidate, remapped nodes and affected relatives. | Stage reorder or creation receipts where needed. Publish source and finish pending views through sync. |
| `browse/single.rs` | Check the opened revision and proposed outline. | Replace the opened file after rechecking it. No project receipt. |
| `sync/views/edit.rs` | Check current preconditions and the proposed view on the receiver and its dependents. | Recheck the revision and cancellation before saving the view. |
| `sync/definition_edit.rs` and `sync/views/rename.rs` | Check tags, inherited requirements, references and affected files. | Publish a single configuration edit directly. Coordinated changes record a property receipt before replacing files. Sync resumes it. |
| `sync/actions/workspace_host.rs` | Check the reviewed workspace and affected source and view changes. | Store approval before source exchanges. Resume from checkpoints and preserve conflicts. |
| `agent/plan.rs` | Include earlier staged effects in the next action's inputs. | Use the source or workspace writer for each step and retain completed steps. |

## Risks / Trade-offs

- A display change could affect a rule. Compare the same resolved values before and after relabeling and regrouping.
- Conservative invalidation can reduce reuse. Count checks per file and compare full results after a cross-file move, a
  provider change and a view-only edit.
- A single cache record grows with the project. Measure cold runs, unchanged runs and edits separately from instrumented
  counts. File-level reuse saves evaluation work and still pays for project discovery and reconciliation.

## Migration Plan

First compare the full evaluator with the existing callers on the same inputs. Switch each reader after its results
agree with the specs. Add persistent reuse last. Compare incremental runs with full runs on identical final inputs. To
roll back reuse, ignore the derived record and run full evaluation. Older readers reject unknown cache fields and can
rebuild their own record. No authored data migration or recovery record change is needed.
