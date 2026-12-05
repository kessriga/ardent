# Source action coverage for Rust and Markdown

## Why

TASK-43 lets a reader or hosted agent build an outline and edit the child it just created. Today a Rust field exposes
its declared type but cannot set it, Markdown exposes checkbox state without an edit, and the agent reviewer recognizes
only a few follow-up edits on a new Rust function.

## What Changes

- Give each packaged parent tag explicit child creation grants. Let its format plugin offer the ordered arguments that
  fit the selected source. A Rust field always requires its type and a named field also requires its name.
- Complete source property grants for the listed declarations. Keep Markdown heading level read-only. A checkbox edit
  changes its marker and preserves its text.
- **BREAKING** for inspector and hosted discovery consumers. Action arguments become ordered `#argument` instances. The
  selectors expose their permitted tag or property references through the shared `allowed-values` mechanism on
  properties and arguments. This replaces the action-level `allowed-types` and `allowed-properties` fields.
- Inspecting a reference opens the existing declaration. Choosing a child type in the picker asks the format plugin for
  the trailing inputs on that parent. CLI invocations and submitted agent plans still put the selector first.
- Preview a creation in memory so a reader can approve a dependent edit against the actions on the actual new child.
  Recheck each step during execution.
- Subtree moves, heading promotion or demotion, reference renaming and language-level refactoring are outside this
  change.

## Capabilities

### Modified Capabilities

- `node-tags` defines argument instances, typed values and context-dependent allowed values.
- `format-components` lets formats describe the arguments of each creation signature.
- `rust-format` specifies parent grants, required field types and editable properties.
- `markdown-format` specifies child grants, checkbox edits and read-only heading levels.
- `source-actions` defines how grants, contextual signatures and verified edits reach callers.
- `outline-browser` displays and inspects argument descriptions and uses the selected signature in the inline form.
- `hosted-agent` reviews dependent actions against a preview before approval.

## Impact

The changes reach the bundled format components, their host, the shared action model, the terminal inspector and the
CLI's hosted plan reviewer. Project tag grants keep their existing spelling. Decisions 5, 8 and 12 govern heading
nesting, format plugin ownership and host-controlled source edits respectively.
