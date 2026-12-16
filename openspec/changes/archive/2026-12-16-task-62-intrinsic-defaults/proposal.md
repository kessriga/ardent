# Proposal

## Why

TASK-62 gives Ardent a consistent answer when it needs a starting value for a missing property. Today clearing an
optional priority can save zero, while a value plugin has no way to declare a starting value for its types.

## What Changes

- Define one fixed intrinsic default per built-in and plugin type. A default can mean absence. For example, a Range
  starts at `0..0`, while `datetime.DateTime` supplies no date.
- Let a property declare a typed default that takes precedence for that property alone. Reject an invalid explicit
  default on save. Check the chosen default against the current constraints whenever Ardent needs it.
- Keep optional properties unset until a value is supplied. Preserve existing values when a default changes.
- **BREAKING** Pressing `x` (`@unset-value`) clears a writable optional value. It no longer saves the default. Clearing
  an inherited value keeps it absent locally. Required and read-only values remain protected.

TASK-61 covers required markers, prompts and applying new requirements to existing nodes. TASK-63 covers inheritance
strategies and the separate action to resume inheritance. Neither workflow changes here.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `node-tags` defines intrinsic defaults, property precedence, validation and the effect of clearing inherited values.
- `plugin-value-types` lets providers declare a fixed value or absence for each type.
- `ardent-schemas` stores typed property defaults and distinguishes absence from explicit values across sync and reopen.
- `outline-browser` lets readers edit property defaults and clears optional values in the viewer and inline.

## Impact

The change touches `ardent-core` declarations, the `ardent-format` value host, the value plugin interface and datetime
package, the `ardent-cli` writers and the `ardent-tui` Inspector and editor. Existing saved values keep their meaning.
The proposed optional `default` key in project and node-local declarations needs maintainer approval before the
`.ardent/` format changes. No new dependency is expected.
