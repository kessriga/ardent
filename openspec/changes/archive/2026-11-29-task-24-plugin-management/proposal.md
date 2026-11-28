# Proposal

## Why

TASK-24 addresses a reinstall that left an old Markdown package in the user configuration directory. Both packages
reported version 0.1.0, but the installed copy lacked the property that shows whether a Markdown item is checked.

## What Changes

- Install the executable and its matching Markdown and Rust packages with a shell installer on macOS and Linux. Support
  both `just install` in a checkout and the README’s `curl ... | sh` command outside one.
- **BREAKING**: `ardent init` requires a terminal and opens **Enabled plugins**. A new project starts with every box
  unchecked. Running it again at the project root edits the selection. Retire its package installation flags and
  prompts.
- Add `ardent plugin ls`, `install`, and `remove` and a scope-first installation picker. Removing a package affects the
  selected installation. Disabling it in init affects the project configuration.
- Keep the release copies available to restore a removed built-in. A built-in is a package the installer supplies. Only
  installed or already enabled plugins appear in init.

## Capabilities

### New Capabilities

### Modified Capabilities

- `ardent-layout` covers installation locations, package management and how init records the project's enabled plugins.

## Impact

This affects the installer, `ardent-cli`, recipe and terminal tests, and the README. It revises TASK-24 criterion 5 to
allow the enablement prompt and editing an existing project. Criterion 11 now requires selecting Markdown during fresh
init. Plugin interfaces, a remote plugin registry, project package update policy, and changes to the browser are outside
this change.
