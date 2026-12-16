# TASK-63 · Let property formulas control inheritance

## Why

A node that stores `[b, c]` and inherits `[a, b]` needs to show `[a, b, c]` without saving a copy of `a`. Ardent already
combines commands across ancestors, and TASK-61 needs the same behavior for required properties.

## What Changes

- Expose the local contribution through `⁘system.property.value`. Reading the property returns its effective value.
- Use `⁘system.property.formula` to calculate that value. Both intrinsic properties are available without evaluating
  another formula. A formula can read `this.value`.
- Supply `replace(this)` on `#system.property`. Support list union through `union(this)`, custom Common Expression
  Language (CEL) expressions and local values alone when the formula is absent.
- Treat a formula result of `null` as successful absence. Report circular reads and evaluation failures separately.
- Let readers clear a value with `@unset-value` and resume inheritance with `@restore-value`. Apply both actions to the
  formula itself as well.
- **BREAKING** Replace the editable `inherit-value` flag with the formula. Read legacy declarations and document
  migration. Formula changes take effect without confirmation and preserve local contributions. They no longer detach
  inheritors or copy values to them.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `node-tags` defines intrinsic properties, formula lookup, replacement, union and command membership.
- `ardent-schemas` distinguishes inherited, cleared and explicit formulas and preserves local ownership across sync.
- `computed-node-properties` defines property inputs, typed results, absence and circular reads.
- `outline-browser` exposes local edits, effective values and restoration in the Inspector and inline.

## Impact

The change reaches the core property model, the embedded CEL evaluator and its host, the CLI's read and write paths, the
terminal editor, and the README. Existing projects can upgrade without rewriting every view entry. Older readers may
reject declarations saved with formula overrides.

TASK-61 owns `⁘system.tag.requires`. TASK-60 owns scheduling. This change leaves action permissions, plugin writers, the
layout of `.ardent/` and the separate mechanism guides out of scope.
