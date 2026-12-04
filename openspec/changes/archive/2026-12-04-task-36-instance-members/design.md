# Instance properties and names

## Context

A tag grants operations for a family of nodes. The format plugin can identify the source ranges that support an
operation on a particular node. A tag grant alone cannot distinguish a free Rust function from a trait method.

## Decisions

- Keep the tag catalog as the description of the prototype. The instance viewer in `ardent-tui` groups effective values
  by the type or assigned tag that contributed them. A declaration keeps its qualified identity when several properties
  share a local name.
- Draw group dividers during rendering. Cursor movement, folding, editing and restoring the selection address rows that
  the reader can select.
- Resolve instance actions through the host's existing discovery operation. Keep inherited actions visible. Compute
  enabled from plugin support and the instance’s disabled-action keys in its anchored `@tags.yaml` entry. Store only
  explicit local disables. Clearing one lets the current grant and plugin decide again. The action picker, property
  editor, CLI and agent share the host’s checks. Property definitions can keep short, shared descriptions.
- Declare `name` on `root` in `ardent-core`. Use the scanner name as a fallback and allow a format to supply its
  intrinsic source spelling. Keep computed display templates distinct. Rust supplies an identifier range for a writable
  parameter name, so setting it can preserve modifiers and return the new node path.

## Risks and trade-offs

Action discovery can finish after the document has changed. Associate results with their document revision and discard
superseded results. Changing a parameter spelling affects its declaration only. A later semantic rename needs a
workspace edit.
