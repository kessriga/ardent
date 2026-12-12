# Proposal

## Why

TASK-32 lets a reader calculate the day before or after a deadline without editing the checkbox. Today the Markdown task
editor checks dates, but a Common Expression Language (CEL) formula sees only text. A separate `datetime` plugin can
supply the same type, validation and operations to any project property.

## What Changes

- Let plugins declare value types and pure operations. Bundle `datetime` with `DateTime`, `nextDate` and `previousDate`.
  Each operation returns a new value one calendar day away and preserves the optional time.
- Change `markdown.task.deadline` from String to `datetime.DateTime`. Keep typed `YYYY-MM-DD` entry, validate on Enter
  and store the accepted text in the same view entry. Readers can still correct older free text.
- Let a formula pass a typed property or a previous result to either operation. Keep existing view field lookups
  available for formulas that read the stored text.
- Let packages declare dependencies. Selecting `markdown-task` in `ardent init` enables `markdown` and `datetime`. Show
  why each is required and save only explicit choices. Resolve the same dependencies when browsing and syncing,
  including in existing projects.
- Report missing or unusable dependencies and keep stored values visible when the type provider is unavailable.

Time entry, a calendar picker and command invocation or write-back (TASK-33) are outside TASK-32.

## Capabilities

### New Capabilities

- `plugin-value-types` defines how a plugin supplies typed values, validation and operations.

### Modified Capabilities

- `ardent-layout` covers package kinds, dependencies, installation, updates and project selection.
- `ardent-schemas` defines the new schema-1 keys and the stored spelling of a typed value.
- `markdown-task` gives the deadline its new type and preserves existing view entries.
- `computed-node-properties` lets CEL call typed operations within its evaluation limits.

## Impact

The change spans the four workspace crates, the component interfaces, the computed and Markdown task guests, a new
datetime guest, release packages, installers, examples and the reader and plugin guides. Projects can reopen existing
deadlines without migration. Older Ardent versions that reject the new manifest keys need a matching older package set.
