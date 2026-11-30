# Property selection in the modal

## Context

In `ardent-tui`, each document already holds every property supplied for a node. The page enumerates each row before
filtering on the plugin’s inline flag. Edit targets use that unfiltered index. A property cursor currently counts only
visible rows and restores its edit target after a document reload. Decision 11 defines the existing formula and string
definitions that readers can edit.

## Goals and scope

Give the property cursor a choice of presentation in `ardent-tui`: inline rows or the modal. Both use the document’s
indexed properties. A second list of copied values would need its own refresh and target matching.

## Decisions

- Register `outline.show_properties` with default `p`. Dispatch movement and editing through the existing `properties`
  keymap context. Keep pane movement and outline actions from reaching the browser behind the modal.
- In `ardent-tui`, record the presentation with the cursor. Use it consistently for row enumeration, movement, target
  lookup and restoration. Opening the modal does not need to expand the node. Esc from the list drops the cursor.
- Draw a centered list with a viewport that follows selection. Render stored and string drafts on their selected row,
  and draw the existing formula editor above the list. Keep the caret and validation errors visible.
- In `ardent-format`, validate that a binding addresses a supplied row, a declared writable field and an existing text
  value. Reject duplicate row bindings. The inline flag controls display in the outline. Both lists submit to the same
  save path.

## Risks

Rows from two view entries can share a name. Keep their original indices for lookup and restore edits by the existing
target identity after reload. If that target disappears during an edit, show the existing stale-target diagnostic and
discard the invalid draft. Never retarget the draft to a neighboring row.
