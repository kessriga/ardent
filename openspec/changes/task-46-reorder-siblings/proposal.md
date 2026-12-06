# Reorder sibling nodes

## Why

TASK-46 lets a reader or hosted agent change the order of existing nodes under one parent. Moving a checklist item
should take its children and deadline with it, even when another item takes its old node path.

## What Changes

- Offer `move-node before <sibling node path>` and `move-node after <sibling node path>` on a permitted source node. For
  example, on `guide.md#Guide/Usage`, `move-node before "guide.md#Guide/Install"` places the Usage section immediately
  ahead of Install.
- Give the outline two configurable shortcuts. `Alt+j` moves the selection down one sibling and `Alt+k` moves it up.
  Each key executes immediately and keeps the moved node selected. Hosted-agent plans show the destination and require
  approval.
- Cover every source-backed sibling sequence in the packaged Rust and Markdown outlines wherever the format permits the
  order and the rescan preserves each subtree.
- Give structural format types the shared prototype `#node`. It declares content and the primary edit and adds
  `@create-node`, `@move-node` and `@delete-node` to the `@set-property` action inherited from `#tag`. Plugins and
  project tags grant specific child types. Mixins retain type `#tag`.
- Expose fixed children through the inspectable `tag.children` property. Show each property directly and remove the
  inspector's duplicate `properties` list.
- Give each plugin tag a qualified ID, `<namespace>.<local-name>`. A format plugin and a view plugin may publish
  distinct tags in the same namespace. The `markdown-task` view plugin adds the required mixin `#markdown.task` to the
  tags of `#markdown.checkbox`, giving every checkbox an optional `deadline`.
- Keep view entries, tags, action restrictions and references on the same nodes through a reorder, including descendants
  whose positional paths change.

Reparenting and moves between tracked source files belong to TASK-38. Language-aware repairs such as changing callers
after reordering Rust parameters remain outside the action.

## Capabilities

### Modified Capabilities

- `node-tags` removes the list of concrete choices from action properties. The action picker lists those choices. The
  inspector looks up properties through each entity’s type and tags.
- `source-actions` defines discovery, grants, destination arguments and the verified result.
- `format-components` defines how a format plugin describes legal placements and source boundaries and identifies its
  type tags.
- `stored-view-properties` binds a mixin property to a stored view field and lets the reader set an empty writable
  property through the ordinary editor.
- `markdown-task` defines the deadline property on `#markdown.task` and saves its value in the node's anchored
  `markdown-task` view entry.
- `markdown-format` covers mixed blocks, sections, lists and their nested contents.
- `rust-format` covers items, fields, variants, signature lists and annotations.
- `outline-browser` adds direct sibling movement and follows the selected node. The property viewer groups inherited
  properties under the direct type and tags. Readers can select a top-level separator, toggle one group with Tab or
  toggle all groups with Shift+Tab. Inline expansions show the same values in the same order without separators. Its
  `children` row lists only fixed children supplied by the type or tags.
- `hosted-agent` binds a reviewed placement to its source, sibling and revision.
- `sync` preserves saved data through a known change in node paths.
- `ardent-layout` defines the package manifest's optional tag namespace and stored view mixin declarations.
- `ardent-schemas` describes the private recovery record for an interrupted view update.

## Impact

The action changes the order in one tracked source file. Ardent may also update view files that contain an affected
anchor or reference, including views for other source files. Implementation spans the format interface and guest
packages, core action and view types, the CLI host and the terminal keymap. Existing format plugins can continue to scan
files without offering moves.
