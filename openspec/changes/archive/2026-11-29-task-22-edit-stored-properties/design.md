# Design

## Context

The browser loads source properties first. In `ardent-cli`, `sync::views::properties` resolves each stored entry’s
anchor, checks its fields and appends its inline rows to that node. At that point the CLI knows which entry supplied a
row. The current browser document carries only the row’s name, display value and visibility. The stored view component
also uses the same `check` operation during sync and document loading. Tightening that operation to reject old text
deadlines would hide the very rows a reader needs to repair.

## Goals / Non-Goals

Carry the identity of an existing stored field from document load through a validated save. Keep the source property
cache independent of view files. Use the existing view file schema, entry IDs and anchor resolution from decisions 1 and
4. The editor needs no operation for inserting a field or creating an entry.

## Decisions

### Bind a writable row to its stored field

In `ardent-format`, parse the optional `writable_fields` mapping on view manifests. The first supported type is `date`,
whose stored value is text. Keep the existing inline-properties interface usable. Add an optional edit interface to the
view component contract in `wit/view/view.wit`. Let the component identify which of its returned rows map to stored
field keys, using row positions within that one contribution. An absent binding means the row is read-only. A matching
display label alone cannot distinguish a computed deadline from a stored deadline.

In `ardent-cli`, attach an edit target only for an enabled plugin, a declared field, a valid row binding and a present
field of the expected storage type. Use the file, plugin, entry ID and field key to identify the target. Carry the
original stored value for conflict detection and for seeding the editor when display text differs. Put the shared target
data in `ardent-core` and the combined browser rows on the document passed to `ardent-tui`. The existing source property
types can still serve the scanner and its cache. A missing optional export leaves old packages usable for reading.

### Validate the replacement at save time

Give the optional edit interface a call for validating the proposed value of one field. In `guests/markdown-task`,
validate the exact input shape and calendar date, including leap years, and return either the accepted text or a reason.
Keep the existing stored `check` permissive for historical text. This preserves the read path and lets sync retain
legacy values. The TUI needs no Markdown-specific date parser. Package the declaration alongside the matching component
through `guests/package.py`.

### Save through the CLI

Decisions 2 and 3 give the host ownership of writes and the view plugin ownership of field validation. Pass a save
operation from `ardent-cli` into the browser, alongside document loading and refresh. On Enter, take the project lock
only for the save. Read the current file, resolve the entry by ID, and recheck the anchor, field, original value and
plugin eligibility against the current document. If a check fails, report it before writing. Apply a valid replacement
to the current entry, run the existing whole-entry check and preserve unrelated data. Reuse the host’s reference
handling and atomic view file writer. Reload the document after success so the value appears immediately.

Writers that take the project lock serialize their changes. Reading the file under the lock preserves a concurrent
change to another entry. Comparing the original field value prevents a stale editor from overwriting a newer value of
the same field. Following a row number or retaining a whole view file from when typing started would lose those
guarantees. An ordinary text editor can replace the YAML between Ardent’s final revision check and its atomic rename. In
that interval Ardent can overwrite the external save.

### Keep keyboard state in the TUI

In `ardent-tui`, keep the property cursor and optional text draft on the open document. Entering property editing opens
the selected node’s rows without toggling any other node. Route keys to the draft first, then the property cursor, then
outline navigation. This lets the reader type ordinary characters such as `q` and use Esc once to discard a draft and
again to leave property editing. Keep the selected row visible when the list scrolls. Restore a surviving edit target by
identity after refresh. If it disappears, leave the document in a usable state and prevent a save to a different row.

## Risks / Trade-offs

- Older hosts reject unknown manifest keys. Distribute the new Markdown task package with its matching host. Reinstall
  the previous package when rolling back the host. The stored deadlines need no conversion.
- A plugin can return an invalid row binding or reject an edit. The host checks the binding before exposing it and
  preserves the file on errors. Existing read-only rows remain available.
- A source file can change while the editor is open. Recheck the node and target at save time, and report an unavailable
  target if the entry no longer belongs to the selected node.
