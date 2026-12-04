## Context

A grant identifies the operation, its target declaration and the tags that granted it. Plugin discovery adds the
arguments and constraints available at a particular source revision. A plugin can withhold an operation on a node even
though the node inherits its declaration.

## Decisions

- Build the property viewer’s action fields from the inherited declaration. Overlay the node’s enabled value and any
  arguments or constraints from discovery. The picker and executor continue to consult the applicable grants.
- Declare both the visibility property and its `set-property` action on `rust.vis-item`. Let each eligible Rust kind
  inherit it. The Rust component checks where each declaration occurs before offering the edit and returns the byte
  change.
- Remove `base` from project YAML and the plugin interface. Read the ordered `tags` list as additional contributors and
  derive the structural relationship from the kind of entity. Reject an unknown project field and invalid prototype
  references.
- Show a tag definition’s type and its contributing tags through the common property viewer. Keep the granting tag
  visible when drilling into a concrete instance. Resolve expanded type and assigned-tag actions for that instance.
- Declare `set-property root.name` on `#root` as the default single-line edit. Rust supplies writable name ranges for
  named declarations and selects a multiline contents editor for a body.
- Allow a format to choose a granted source property as a type’s primary edit. The Rust receiver uses `receiver-form`;
  ordinary parameters inherit the root name edit.
- Record a Boolean property’s keyword in the format declaration. The host checks both the exact marker bytes and the
  Boolean the plugin reads after the change.
- Save the original candidate paths on an ambiguous `@tags` entry that carries action restrictions. An exact match on
  any of those paths preserves the restriction across later fingerprint changes. Confirmation releases the other paths.
- Leave one cell of padding at the right of the property viewer body. The outline shows the inline rows themselves when
  opened and uses the full label width in either state.

- Keep the original editable source range for revision checks. Project the Rust body into the same text for the source
  pane and the draft, map syntax highlights to file offsets, and restore the file layout on submit. Direct
  `edit-contents` calls continue to accept source text verbatim.

## Risks

Changing the declaring owner changes the qualified identity used by project configuration. A saved per-node restriction
must continue to restrict that node. A definition-wide display override on the shared prototype affects every inheritor.
