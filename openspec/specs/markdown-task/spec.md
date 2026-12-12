# markdown-task Specification

## Purpose

Keep a deadline with a Markdown checkbox across browser sessions while leaving the checkbox and its text in the source
file.

## Requirements

### Requirement: Show an optional deadline on the anchored checkbox

The `markdown-task` view plugin SHALL require `markdown` and `datetime`. When enabled, it SHALL add `markdown.task` as a
prototype in the `tags` of `markdown.checkbox`. Every checkbox SHALL inherit the mixin's optional `datetime.DateTime`
property `markdown.task.deadline`. The full property list SHALL show its declaration and its value, including an unset
value. The plugin SHALL set `inline` and `show-when-empty` to true on the deadline declaration.

#### Scenario: Inspect the checkbox type

- **WHEN** a reader opens `#markdown.checkbox` and unfolds `tags`
- **THEN** it lists the `#markdown.task` mixin, and following that tag shows its `deadline` declaration and its type
  `#system.tag`
- **AND** each checkbox inherits `deadline` through its type and keeps its own `tags` list

#### Scenario: Two unchecked siblings

- **WHEN** only the second of two unchecked Markdown checkboxes has a stored deadline of `2026-12-01`
- **THEN** the second shows `checked: false` and `deadline: 2026-12-01` inline and the first shows `checked: false` and
  an empty `deadline` row inline
- **AND** the full property list shows `deadline` on both checkboxes, empty on the first and populated on the second
- **AND** inspecting either deadline opens the same `markdown.task.deadline` declaration

#### Scenario: Checked item with and without a deadline

- **WHEN** two checked items have entries and only one entry has a deadline
- **THEN** both show `checked: true` and a `deadline` row inline, with the value empty on the checkbox without a
  deadline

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
- **THEN** the checkbox still shows `checked`, `#markdown.checkbox` loses the plugin’s mixin, and its instances omit the
  deadline
- **AND** the stored view entry stays on disk

### Requirement: Set a checkbox deadline to a calendar date

With `datetime` available, every checkbox deadline SHALL be editable, including an unset deadline and older free text.
The ordinary editor SHALL show `YYYY-MM-DD` on entry. On Enter, Ardent SHALL ask `datetime` to validate the date and
store the accepted text in the supplying view entry. A failed submission SHALL keep the draft open for correction.

#### Scenario: Save a leap day

- **WHEN** a reader replaces an existing deadline with `2028-02-29` and presses Enter
- **THEN** the checkbox shows `2028-02-29` and the view entry contains that text

#### Scenario: Reject invalid typed input

- **WHEN** the reader submits an empty deadline, `2026-02-29`, `2026-2-4`, `2028-02-29T09:30`, or `next Friday`
- **THEN** the plugin reports that a valid date in YYYY-MM-DD format is required
- **AND** the stored deadline retains its previous value

#### Scenario: Correct an older deadline

- **WHEN** a checkbox has a stored text deadline of `next Friday`
- **THEN** opening the editor shows that text and the reader can replace it with `2026-12-04`

#### Scenario: A checkbox has no deadline

- **WHEN** the reader selects an unset deadline in the inline or full property list and presses the edit key
- **THEN** the ordinary editor opens with an empty value and the stored data stays intact
- **AND** saving `2028-02-29` supplies the deadline in the checkbox’s anchored `markdown-task` entry and reveals the
  value inline
- **AND** the Markdown source keeps its original contents

#### Scenario: Correct a rejected date in place

- **WHEN** a reader submits `2027-02-29` and corrects the year to `2028` in the open editor
- **THEN** Enter saves `2028-02-29` with no time and preserves the other fields, entry ID and source bytes

### Requirement: Keep deadlines readable without the type provider

When `markdown` and `markdown-task` are available but `datetime` is missing or unusable, Ardent SHALL display the stored
deadline text, explain which dependency failed and disable typed edits and date operations. Restoring the provider SHALL
restore those capabilities on reopen.

#### Scenario: Recover a missing provider

- **WHEN** the reader opens a project after removing the last copy of `datetime`
- **THEN** the checkbox shows the saved deadline as read-only and the diagnostic identifies `markdown-task -> datetime`
- **AND** reinstalling `datetime` and reopening allows editing the same deadline without a migration
