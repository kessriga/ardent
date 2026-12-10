# Proposal

## Why

TASK-50 lets readers browse YAML by key, select an individual sequence item and inspect its source. Projects need a way
to identify collapsed items such as services by a meaningful field while keeping node paths predictable.

## What Changes

- Bundle a YAML format plugin for `.yaml` and `.yml`. Outline mappings, sequences and documents in source order. An
  alias has its own source location.
- Edit written YAML scalar entries and items through `set-property system.node.content`. Use the same action for Rust
  function bodies and retire the dedicated content action.
- Let a tag supply the presentation label of a node. Ship reusable list-position and child-summary tags. Projects
  explicitly assign their own domain tags, including the example `#service`.
- Give CEL formulas an ordered list of direct children. Keep positional lookup separate from lookup by a child's
  intrinsic name.
- Show namespaces as written in the tag browser and individual providers in settings. Markdown list items adopt the same
  list presentation, including `item.1` for a singleton.

- **Breaking:** Replace project rules keyed by exact node path with tag-declared formulas and labels. Remove the
  top-level `computed` setting and its per-node formula writer. Show checkbox progress on each Markdown checklist.

## Capabilities

### New Capabilities

- `yaml-format` defines YAML file recognition, source ranges, scalar content, list items, aliases and document
  boundaries.

### Modified Capabilities

- `source-actions` unifies source content editing with other property edits.
- `ardent-schemas` preserves existing per-node restrictions on content edits.
- `node-tags` defines the shared presentation property and the utility tag declarations.
- `ardent-layout` retires the top-level `computed` setting.
- `format-components` supplies prototype tags and expressions on existing format types.
- `computed-node-properties` defines direct-child inputs and tag-supplied computations.
- `outline-browser` defines label precedence, fallback, namespace groups and provider settings.
- `markdown-format` applies the list-item mixin to items and the check-counter mixin to lists.
- `hosted-agent` updates the catalog group named in the existing project-tag creation scenario.

## Impact

The change reaches guest packaging, the core declaration model, the CLI's plugin catalog and computed-property inputs,
and the TUI's tag browser. The example project exercises the packaged plugin and explicit tag assignment together.
Collection editing, automatic domain tag assignment and alias expansion are outside TASK-50.
