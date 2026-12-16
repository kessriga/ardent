# TASK-61 · Let tags require properties

## Why

A one-off task can omit its due date. A recurring task needs that same property, yet today its declaration imposes one
rule on every task.

## What Changes

- **BREAKING** Move property requirements from `⁘system.property.required` to `⁘system.tag.requires`. Read legacy flags
  on existing projects and write the new form when saving the affected declarations.
- Let a tag name local and inherited properties. Combine the lists with a fixed, read-only `union(this)` formula. Show
  each requirement once and identify every tag that contributes it.
- Validate a required formula's dependencies when defining or changing the rules. Reject a dependency on an optional
  property and explain which requirement is missing. Readers can still edit unrelated optional values.
- Mark required properties with `*` in the property list and inline. On creation and tag assignment, offer a valid
  default for each missing value and ask once per owner and property.
- When a tag gains a requirement, initialize existing nodes together. Ask once per property if a default is absent or
  invalid. Each node owns its initial value even when many nodes share one stored copy.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `node-tags` defines which tag requires a property and how requirements accumulate.
- `computed-node-properties` checks formula dependencies in each context that requires the result.
- `source-actions` distinguishes a suggested default from a supplied creation value.
- `outline-browser` shows requirements and handles drafts, changes to existing nodes and cancellation.
- `ardent-schemas` records local requirements and preserves initialized values across edits, sync and reopen.

## Impact

`ardent-core` resolves requirements. `ardent-cli` validates declarations, previews changes and commits affected views.
`ardent-tui` displays the results. Formula checks use the existing Common Expression Language (CEL) support in
`ardent-format` and the computed guest. Existing format plugin exports remain valid.

The proposed configuration and tag view changes need review before implementation. Update the object model and migration
instructions with the feature. TASK-60 owns the task plugin and scheduling. This change leaves action arguments, tag
applications and composite fields under their existing rules.
