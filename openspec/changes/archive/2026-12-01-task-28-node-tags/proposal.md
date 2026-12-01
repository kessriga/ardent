# Proposal

## Why

TASK-28 lets nodes share a definition while keeping their own values. Readers can use two tags on a checkbox, see both
in the outline, and distinguish fields with the same name when editing.

## What Changes

- Give every node an immutable format-defined type tag. Keep the existing node path, kind, and fingerprint.
- Give tags one common root. The predefined `#tag` declares color for custom tags. Resolve properties by the tag that
  first declares them, even when several inheritance paths reach that declaration.
- Read manually authored tag definitions and per-source assignments from project YAML. Include a working example with
  two colored tags and two independently editable priority fields.
- Expose heading level, boolean checkbox state and written Rust visibility through type tags. **BREAKING**: the Rust
  source property for a written language type becomes `declared-type`. Consumers of the old source property must update
  their lookups.
- Leave commands to create, assign or list tags, required children, and source-editing actions to later work.

## Capabilities

### New Capabilities

- `node-tags` defines tag inheritance, property identity, and per-node values.

### Modified Capabilities

- `ardent-layout` locates project tag definitions and per-source assignments.
- `ardent-schemas` describes typed structure nodes and stored tag entries.
- `format-components` supplies format-owned tag definitions and node types, including a convention for scanner-only
  components.
- `markdown-format` supplies heading and checkbox properties.
- `rust-format` distinguishes a node's type tag from its declared Rust type.
- `outline-browser` renders colored tag suffixes and distinguishes property rows when names coincide.

## Impact

The change reaches the core model, format component boundary, bundled Markdown and Rust packages, CLI sync and browser
loading, and terminal rendering and editing. Project-authored tags and values must survive a cache rebuild. Existing
checkbox consumers include the markdown-task view plugin and the example CEL formulas.
