# Design

## Context

The Rust scanner already reads the optional tree-sitter `trait` field on an `impl_item`. The Markdown guest shows how a
format plugin can refine a structural kind during the tag pass. The outline browser already receives a document snapshot
and calls back into the CLI to save edits. Decision-8 keeps file access in the host. Decision-2 makes sync responsible
for deriving structure from changed source, and decision-7 allows a failed scan to retain the last good structure.

## Goals / Non-Goals

A script and a reader must be able to submit the same complete request. The source write applies to one existing file
and one selected parent. Agent confinement, general command menus, trait member resolution and cross-crate Rust name
resolution belong outside this change.

## Decisions

### Separate a tag's permission from a call's arguments

In `ardent-core`, extend tag definitions with a list of permitted actions. Key a create permission by verb and qualified
child type. Use the existing base traversal to combine contributions. Resolve permissions against the active format's
supported actions on the selected source node. A custom tag can contribute a grant but cannot teach a plugin how to edit
a different parent. Older definitions contribute an empty list.

Pass requests as ordered argument values. For this change text arguments suffice. The host consumes the first argument
as the child type and passes all remaining arguments to the format plugin. Hard-coding a second argument called `name`
in the host would impose the Rust function signature on every future child type.

### Let the guest describe and prepare an insertion

Add optional exports in `wit/format.wit` for tag grants, discovery of supported creation signatures on a parent, and
preparation of a single insertion. Describe each argument with a name and whether it is required. Select the parent in
the same scan revision as the submitted bytes. The plugin receives the source bytes and a source parent identity. Its
result carries an offset and inserted bytes, or a diagnostic. In `ardent-format`, enforce the existing guest limits,
handle missing exports and validate bounds. A whole-file replacement would give a plugin unnecessary control over
unrelated source.

In `guests/rust`, declare both refined tags with base `impl`. Emit a tag group even when the impl has no property
values. Use the presence of the syntax node's `trait` field to choose its type. Require an inherent impl with a parsed
body at insertion time. Validate the entire supplied name as a Rust function identifier, including raw identifiers.
Compare equivalent raw and ordinary spellings when checking explicit local conflicts. Insert before the closing brace of
the actual declaration list, preserving existing bytes, local line endings and indentation. The stub has no receiver or
parameters. The plugin performs syntax and local checks only. Other impls, macros and conditional compilation can also
affect whether a crate builds.

### Give both callers the same operation

In `ardent-cli`, add a source action module that resolves the node, lists permitted actions, validates and executes a
request, and refreshes through sync. Proposed command-line spelling:

```sh
ardent action list 'src/engine.rs#impl Engine'
ardent action run 'src/engine.rs#impl Engine' create rust.fn reset
```

Discovery reports the ordered signature `create rust.fn <name>`. Invocation accepts argument boundaries from the process
argument vector and returns a diagnostic and failing exit status on rejection. Neither command needs stdin. This gives
task-31 a working example without claiming to restrict a separate process's filesystem permissions.

### Create a child in place

In `ardent-tui`, Create child reveals a temporary row beneath the selected parent, expanding the parent as needed. Keep
the draft in browser state with its parent and source revision. Opening or editing it writes nothing to the source,
structure or views.

Use discovery to populate the row. With one permitted child type, select it and focus its first required argument. With
several, let the reader choose a type in the row, then show its fields in plugin order. A type with no required
arguments is ready for explicit submission. With no permitted types, Create child is unavailable.

For an inherent Rust impl the row can read `+ fn  Name: [reset]`. Enter submits `create rust.fn reset` through the same
operation as the headless command. Keep the draft and select the name alongside its diagnostic after a name error.
Escape discards the draft and returns focus to the parent. After a successful write and sync, select the new source
child. If the write committed but sync failed, report that outcome and offer a refresh without resubmitting the draft.

### Check the candidate before writing

Serialize Ardent writers to the project. Resolve the parent against current tracked source bytes, verify its effective
permissions, and check the displayed revision for browser requests. Reject stale or failed scans even when a cached
outline still exists. Apply the single insertion in memory. Scan the candidate and verify it adds the requested direct
source child at the insertion under the selected parent. A rescan alone would also accept valid syntax in the wrong
block.

Limit the write to a tracked regular file under the project and recheck its identity and content before committing.
Preserve file permissions and use same-directory atomic replacement. A write failure must preserve the original. Account
for symlinks and hard links before replacing a target. If the write succeeds and the subsequent sync fails, report both
facts so the caller can refresh without repeating the insertion.

## Risks / Trade-offs

- Exact comparisons with `rust.impl` will see the refined type. Document both names and the common base. Rebuild the
  packaged guest so its new component hash triggers a rescan using the existing cache rules.
- A project lock serializes Ardent processes. Editors can still race the final file check. Keep that interval small,
  reject observable conflicts and document the concurrency guarantee.
- Task-31 owns the broader decision about who may write source. The optional plugin exports and host write path here are
  a proposal for its first example. Review that boundary before implementing the write path.
