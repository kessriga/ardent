# Source action coverage for Rust and Markdown

## Why

TASK-43 lets a reader or hosted agent build an outline and edit the child it just created. Today a Rust field exposes
its declared type but cannot set it, Markdown exposes checkbox state without an edit, and the agent reviewer recognizes
only a few follow-up edits on a new Rust function.

## What Changes

- Give each packaged parent tag explicit child creation grants. `@create-node` takes one required argument,
  `child-type`. The new node's declarations determine which properties need values, including those on required
  children.
- Complete source property grants for the listed declarations. Keep Markdown heading level read-only. A checkbox edit
  changes its marker and preserves its text.
- **BREAKING** for inspector and hosted discovery consumers. Action arguments become ordered `#argument` instances. The
  selectors expose their permitted tag or property references through the shared `allowed-values` mechanism on
  properties and arguments. This replaces the action-level `allowed-types` and `allowed-properties` fields.
- Let any caller preview an action with its arguments. The host returns the outstanding properties and their owners, or
  a verified candidate ready for review. Preview leaves the project untouched. CLI and plan shorthand keep the selector
  first.
- Save required authored properties in the new node's per-source tag entry when approval publishes the source. Recover
  an interrupted creation on sync.
- Show inherited and own properties under named dividers and select a child type from a keyboard-operated dropdown.
- Use `final` to close a tag to new child and property declarations. Put contextual tag references under `tags`.
- Review dependent edits against the proposed child and recheck each step during execution.
- Subtree moves, heading promotion or demotion, reference renaming and language-level refactoring are outside this
  change.

## Capabilities

### Modified Capabilities

- `ardent-schemas` records required members, typed literal choices and contextual tag applications.
- `node-tags` defines argument instances, required declarations and typed allowed values.
- `format-components` lets formats describe prospective nodes, required children and source-specific property
  constraints.
- `rust-format` specifies parent grants, required field types and editable properties.
- `markdown-format` specifies child grants, checkbox edits and read-only heading levels.
- `source-actions` defines how callers preview an action, supply missing property values and publish a verified edit.
- `outline-browser` inspects argument declarations and collects outstanding properties in the inline form.
- `hosted-agent` reviews dependent actions against a preview before approval.

## Impact

The changes reach the bundled format components, their host, the shared action model, the terminal inspector and the
CLI's hosted plan reviewer. Project tag grants keep their existing spelling. Decisions 5, 8 and 12 govern heading
nesting, format plugin ownership and host-controlled source edits respectively.
