# TASK-69 · Validate and publish one complete action

## Why

Renaming `notes.md#Plan` to `notes.md#Design` can move a stored priority with the heading and rewrite a reference in a
view for `other.md`. Today a reader can approve the source edit before Ardent has determined which other files it will
change, and a precondition can expire during preparation.

## What Changes

- Use one proposal for a project Markdown heading rename, whether the caller runs the action directly or reviews it
  first. Show the source diff and summarize the affected assignments, stored values, declarations and references.
- **BREAKING** Require fresh review if someone edits a file Ardent will replace, even in an unrelated field. Detect new
  references to the heading. Allow unrelated edits elsewhere. Recheck a changed read-only input against the rule that
  used it.
- **BREAKING** Block a command if its target or any entity it would change already has an error. Include owners of
  rewritten references. Leave every writable property available for direct editing, even when the reader previews the
  edit or it leaves other errors to repair.
- Recheck permissions, format support, restrictions, inputs and explicit preconditions under lock immediately before the
  first write. Publish the checked change once. A rejected edit leaves no work for sync to finish.
- Save authorized edits that introduce missing required values, calculation errors or invariant failures. Report the
  errors on the resulting entities. A fresh sync must reproduce the checked result.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `source-actions` binds review and execution to the complete heading rename and distinguishes conflicts from harmless
  changes.
- `commands` defines which existing errors block a command and preserves direct property repairs.
- `sync` preserves the checked identities, values, references and diagnostics after a rename or an interrupted write.
- `ardent-schemas` records the prepared replacements and their revisions for heading recovery.

## Impact

TASK-69 implements phase 5 of Backlog DOC-3. Add `ardent-actions` to the workspace and fast gate. Use `ardent-eval` for
current and proposed values. Keep project storage in `ardent-cli` and show the same review notes in the CLI, terminal
and hosted review. Existing approval digests for heading renames will need a fresh preview.

Keep the existing action spelling, plugin interfaces and authored file formats. Extend the reorder receipt to store the
exact configuration and view replacements for a heading rename and a checksum of the complete plan. Keep reading earlier
receipts. Record a view's private location before removing it so sync can recover an interrupted removal. A new Markdown
command, migration of other writers, changes to multi-step plan execution and a separate storage crate are out of scope.
TASK-70 covers the remaining writers and plan integration.
