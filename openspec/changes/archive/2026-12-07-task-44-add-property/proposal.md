# Proposal

## Why

TASK-44 lets readers declare a property where they need it. Today a reader can edit project configuration to give every
node carrying `#review` a review note, but cannot give just the function `parse` its own review note through the
outliner.

## What Changes

- Press `o` in the property viewer to invoke `@add-property` on the inspected node or tag. The action takes no
  arguments. A draft at the bottom of the owner's group asks for `root.name` and `property.value-type`. Readers can
  specify fixed options or restrict a reference by the target's effective tags.
- Keep a tag's declaration in project configuration. Store a concrete node's declaration in its anchored `@tags.yaml`
  view entry, even before the reader supplies a value. A node and a tag can each own a property with the same name.
- Add the Boolean `property.inherit-value`, defaulting to true. Set it to false on `tag.final` and `root.description`. A
  fresh function starts open even when its type is final. A final entity still permits edits to existing writable
  properties, including list additions.

Project tags can also supply typed values for their own or inherited project properties under `fields`. The property
viewer reads and edits these values. The property's inheritance setting governs what other entities receive.

Node references in project property declarations, tag fields and named child defaults follow their targets through
renames and moves. A fixed reference choice follows its target even before a reader selects it.

## Capabilities

### Modified Capabilities

- `outline-browser` gains the property viewer action and an inline declaration draft in the owner's group.
- `node-tags` distinguishes inheriting a declaration from inheriting its value and resolves node-owned properties.
- `ardent-schemas` defines how to persist declarations, values and restrictions and diagnose invalid additions.
- `ardent-layout` extends the existing per-source tag view entry to carry a node's declarations through sync.

## Impact

The change touches declaration resolution and serialization in `ardent-core`, property loading and saving in
`ardent-cli`, and the viewer in `ardent-tui`. A plugin's existing final flag continues to close its own definition. The
visible change for its concrete nodes is that their own `final` value starts false.

Creating project tags, assigning tags from the outline (TASK-47), editing source through this action, and adding a CLI
or hosted-agent command are outside TASK-44.
