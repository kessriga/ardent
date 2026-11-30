# Stored view property changes

## MODIFIED Requirements

### Requirement: Edit only an existing writable stored field

Ardent SHALL offer stored value editing only for a row that the enabled view plugin associates with an existing writable
field of its contributing view entry, regardless of inline visibility. Source properties, computed rows and
contributions from plugins without edit support SHALL remain read-only as stored values. Each editable row SHALL address
its own entry and field.

#### Scenario: Two entries contribute the same label

- **WHEN** two entries contribute deadline rows to one node and the reader edits the second row
- **THEN** only the second entry’s deadline changes

#### Scenario: A computed row shares a writable field’s name

- **WHEN** a plugin displays a computed row with the same label as a writable field
- **THEN** the computed row stays read-only

#### Scenario: Save a hidden writable field

- **WHEN** a view plugin supplies a non-inline row bound to a declared writable text field and the reader saves a valid
  replacement from the modal
- **THEN** reopening the project shows the replacement in the modal and the inline list still omits the row
