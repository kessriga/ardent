# Proposal

## Why

Today a reader who spots a wrong deadline on a Markdown checkbox must find its view entry and edit the YAML by hand.
TASK-22 lets the reader correct an existing stored property on the node where it appears.

## What Changes

- In outline mode, Tab toggles the selected node’s properties. Pressing `e` shows those properties if they are hidden,
  enters property editing mode, and places the cursor on the first property row when one exists.
- Up and Down move the cursor through the node’s property rows. Writable rows use the main text color. Read-only rows,
  including source properties such as `checked` and computed properties, appear gray. Esc returns to the same node in
  outline mode.
- On a writable row, a second `e` opens the current value for ordinary text editing. Enter submits the draft to the view
  plugin. On success, Ardent saves the value, displays it immediately, and returns the cursor to the row. The value also
  appears after reopening. Esc discards the draft and returns to the row.
- If validation fails, show the plugin’s reason and keep the draft open for correction. Only a successful save may
  change the stored value. The host updates the selected field in its existing view entry and preserves the anchor, the
  source file, and unrelated view data.
- For `markdown-task`, accept a replacement deadline only when it is a real calendar date in `YYYY-MM-DD` form. For
  example, `2028-02-29` is valid. An empty value, `2026-02-29`, or `next Friday` leaves the saved deadline intact. A
  previously stored free-text deadline stays visible and available for correction.

Adding a property row, including a first deadline on a checkbox, belongs to a separate task. Natural-language date
parsing is outside this proposal.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `outline-browser` covers entering and leaving property editing mode, moving the row cursor, and editing a value.
- `stored-view-properties` identifies which displayed rows correspond to writable fields and how Ardent saves an edit to
  the owning view entry.
- `ardent-layout` lets a view plugin declare writable fields and their types in its package manifest, `plugin.yaml`.
- `ardent-schemas` specifies which entry keeps its ID when an invalid plugin manifest prevents sync from changing one of
  the files. Existing manifests without these declarations continue to supply read-only rows.
- `markdown-task` declares the existing `deadline` field as an editable date and validates replacement values.

## Impact

The terminal browser needs the owning view entry and field for each writable row. The CLI uses that identity to save
through the host’s existing view storage. The view plugin supplies field validation, as specified in decision-3. The
Markdown task package and reader guide will describe the date format and editing keys. Deadlines remain text in the
existing view file schema.
