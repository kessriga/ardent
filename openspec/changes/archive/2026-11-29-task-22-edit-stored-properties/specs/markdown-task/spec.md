# Spec Delta

## ADDED Requirements

### Requirement: Replace an existing checkbox deadline with a calendar date

The Markdown task view plugin SHALL expose an existing deadline on an eligible checkbox as writable. For a replacement
it SHALL require a real calendar date with four ASCII year digits, two month digits and two day digits, separated by
hyphens in `YYYY-MM-DD` order. Ardent SHALL store the accepted date as text. An existing text deadline SHALL remain
visible and editable even if it predates this input rule.

#### Scenario: Save a leap day

- **WHEN** a reader replaces an existing deadline with `2028-02-29` and presses Enter
- **THEN** the checkbox shows `2028-02-29` and the view entry contains that text

#### Scenario: Reject invalid typed input

- **WHEN** the reader submits an empty deadline, `2026-02-29`, `2026-2-4`, or `next Friday`
- **THEN** the plugin reports that a valid date in YYYY-MM-DD format is required
- **AND** the stored deadline retains its previous value

#### Scenario: Correct an older deadline

- **WHEN** a checkbox has a stored text deadline of `next Friday`
- **THEN** opening the editor shows that text and the reader can replace it with `2026-12-04`

#### Scenario: A checkbox has no deadline

- **WHEN** the reader enters property editing mode on a checkbox without a deadline
- **THEN** the checkbox shows its read-only checked state and Ardent creates neither a deadline row nor a view entry
