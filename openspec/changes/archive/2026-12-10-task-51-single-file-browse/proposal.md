# Proposal

## Why

TASK-51 lets a reader inspect and edit one structured file without initializing a project. TASK-50 needs the same
operation for Settings so an edit reaches the selected value in the actual configuration file.

## What Changes

- Give `ardent browse` an optional file argument. An explicit path opens that file directly, including an ignored file
  inside a project. With no file, both `ardent` and `ardent browse` open the project browser.
- Select the format by matching the file against user-installed format plugins' manifest patterns. Project pins and
  tracking rules apply only to project browsing.
- Build the outline, preview and property inspector from the selected file. Offer source edits granted on the selected
  node and supported by its format plugin. Single-file browsing creates no project, structure cache or stored view
  entries and offers no project tag assignment.
- Let another browser view open a file with a known format and validate candidate bytes before a save. TASK-50 owns YAML
  support, the Settings key cycle, provider grouping and configuration validation rules.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `outline-browser` gains direct and embedded single-file browsing.
- `source-actions` gains guarded source edits for a file opened outside project sync.

## Impact

`ardent-cli` handles file selection, format loading and source publication. `ardent-tui` presents the file using the
existing outline, preview and property editor. The README will document the new invocation and plugin selection. The
change requires no migration.
