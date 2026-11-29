# Markdown task deadlines

## Purpose

Keep a deadline with a Markdown checkbox across browser sessions while leaving the checkbox and its text in the source
file.

## ADDED Requirements

### Requirement: Show an optional deadline on the anchored checkbox

The `markdown-task` stored view plugin SHALL expose the entry’s optional `deadline` text field as an inline property
when the target format is `markdown` and the target node has the source property `checked` with value `true` or `false`.
If the field is absent or the node is ineligible, the plugin SHALL return no deadline.

#### Scenario: Two unchecked siblings

- **WHEN** a Markdown list contains two unchecked checkbox items and a plain item, only the second checkbox has an
  anchored entry with deadline `2026-12-01`, and the reader opens all three nodes’ properties
- **THEN** the second checkbox shows `checked: false` followed by `deadline: 2026-12-01`
- **AND** the first shows only `checked: false` and the plain item shows no deadline

#### Scenario: Checked item with and without a deadline

- **WHEN** two checked items have entries and only one entry has a deadline
- **THEN** both items show `checked: true` and only the item with the deadline displays it

#### Scenario: An entry points to a plain Markdown list item

- **WHEN** an entry with a deadline is anchored to a plain list item in the same Markdown file
- **THEN** opening that item’s properties shows no deadline

### Requirement: Read deadlines from the stored view

For `notes.md`, Ardent SHALL read the deadline from `fields.deadline` in the anchored entry in
`.ardent/views/notes.md/markdown-task.yaml`. Rebuilding the cache and reopening the unchanged document SHALL restore the
same deadline on the same checkbox and preserve the source and valid view file byte for byte.

#### Scenario: Reopen after deleting the cache

- **WHEN** the reader closes Ardent, deletes `.ardent/cache/`, and reopens the project with `markdown-task` enabled
- **THEN** the same checkbox shows its original deadline, and the bytes of `notes.md` and its view file match their
  contents before the rebuild

#### Scenario: The view plugin is unavailable

- **WHEN** the Markdown format plugin is available and the reader reopens the same project with `markdown-task` disabled
  or its package missing
- **THEN** the checkbox still shows `checked`, the deadline row is absent, and the stored view entry stays on disk
