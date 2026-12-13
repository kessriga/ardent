## ADDED Requirements

### Requirement: Move a writable DateTime property by one day

The datetime plugin SHALL contribute `>datetime.nextDate` and `>datetime.previousDate` through `⁘system.root.commands`
on `#datetime.date-property`. Each command SHALL use the corresponding pure function and request a single ordinary edit
of the selected property. A command SHALL report success only after the edit succeeds. Neither command SHALL offer a
display-only fallback. Calling the functions from CEL SHALL remain side-effect free.

#### Scenario: Override an inherited date

- **GIVEN** a node inherits a writable date from a tag
- **WHEN** the reader runs Next date
- **THEN** Ardent saves the new date on the node and preserves the tag's value
- **AND** if the inherited date changed before saving, Ardent rejects the edit

#### Scenario: Change a project date

- **GIVEN** a writable `⁘issue.due` holds `2028-02-28` and has type `#datetime.DateTime`
- **WHEN** the reader runs Next date and reopens the project
- **THEN** `⁘issue.due` holds `2028-02-29` and the source file is unchanged
- **AND** Previous date restores `2028-02-28` through the same property edit

#### Scenario: Change a Markdown deadline

- **GIVEN** a checkbox has a writable `⁘markdown.task.deadline` of `2029-01-01`
- **WHEN** the reader runs Previous date on that property
- **THEN** the stored view records `2028-12-31` for that checkbox and other values stay unchanged
- **AND** neither selecting the checkbox itself nor selecting a String property offers the date commands

#### Scenario: Decline an unavailable edit

- **WHEN** the selected date is empty, invalid, read-only or lacks its provider
- **THEN** neither date command is offered and direct invocation reports a reason without writing
- **AND** a formula can still compute the next day from a valid read-only date with its provider available

#### Scenario: Reject a stale edit

- **WHEN** the value, type or permission changes after discovery and before the command saves
- **THEN** the command fails without replacing the current value or reporting a successful edit

#### Scenario: Reject calendar overflow

- **WHEN** the reader requests Next date on `9999-12-31` or Previous date on `0000-01-01`
- **THEN** the reader sees a range error and the saved date stays unchanged
