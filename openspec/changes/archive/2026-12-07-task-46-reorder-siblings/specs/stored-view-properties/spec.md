# Tag properties backed by stored views

## ADDED Requirements

### Requirement: Bind a stored field to a tag property

An enabled view plugin MAY declare a mixin in its tag namespace and associate a stored field with one of its properties.
The node inspector SHALL resolve that property through the applied tag. It SHALL read the value from the resolved view
entry, retain the field’s edit binding and show the tag's declaration when the reader inspects the row. The edit SHALL
preserve the entry's identity and unrelated data. Plugins without tag declarations SHALL retain their existing inline
rows and edit bindings.

#### Scenario: Edit a view-backed property through its tag

- **WHEN** a reader changes the date on a checkbox with a `markdown.task.deadline` value
- **THEN** the plugin validates the replacement and the host writes it to the supplying entry in `markdown-task.yaml`
- **AND** the property viewer shows the new value once for `markdown.task.deadline` and the node's project tag entry
  stays intact

#### Scenario: Two entries supply the same tag property

- **WHEN** two entries anchored to one checkbox both supply `markdown.task.deadline`
- **THEN** the checkbox inherits `markdown.task` through its type and both deadline rows lead to the same property
  declaration
- **AND** editing the second row replaces only the second entry’s `fields.deadline`

#### Scenario: An inherited view property has no stored value

- **WHEN** a node inherits a view property whose inline settings hide empty values, and no existing field supplies it
- **THEN** the full inspector shows the empty property and its declaration and the inline list omits it
- **AND** the usual edit key opens the empty value if its plugin declares the field writable

## MODIFIED Requirements

### Requirement: Edit an existing or unset writable stored field

The ordinary property editor SHALL accept both populated and unset properties declared writable by an enabled view
plugin. An existing row SHALL retain its own entry and field as its edit target. The same rules SHALL apply regardless
of inline visibility. Source properties, computed rows and contributions from plugins without edit support SHALL remain
read-only as stored values.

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

### Requirement: Save the validated replacement

The host SHALL validate the draft with the owning plugin before writing. A first save SHALL fill the field in the sole
eligible entry for that plugin and node, or create an anchored entry if none exists. The host SHALL reject ambiguous,
stale or unavailable targets without writing. Opening, canceling or rejecting a draft SHALL preserve the source and view
data. Saving SHALL preserve other entries and unrelated fields.

#### Scenario: First save without a view entry

- **WHEN** a node inherits a writable property, has no view entry for that plugin, and the reader saves a valid value in
  its empty row
- **THEN** the host creates one entry anchored to that node with the accepted field value
- **AND** reopening the project shows the saved value on the same node

#### Scenario: First save can use one existing entry

- **WHEN** exactly one eligible view entry is anchored to the node and it lacks the field being set
- **THEN** saving a valid value adds the field to that entry and preserves its ID, creation time, anchor and other
  fields

#### Scenario: More than one entry could receive the value

- **WHEN** two entries for that plugin on the node both lack the field and the reader attempts to set the inherited
  property
- **THEN** the host reports the ambiguity and the view file keeps its original bytes

#### Scenario: Another writer fills the field before the first save

- **WHEN** another session supplies a value after the reader opens an unset property and before the reader saves
- **THEN** the host rejects the stale edit, preserves the other session's value and creates no duplicate entry

#### Scenario: Leave an empty property without saving

- **WHEN** the reader opens an empty writable property and cancels, or the plugin rejects the first submitted value
- **THEN** the host creates neither a field nor an entry, and any previously absent view file stays absent

#### Scenario: Reopen after a successful edit

- **WHEN** the reader saves a valid replacement, closes the browser and reopens the project
- **THEN** the same node shows the saved value and the entry retains its ID, creation time, anchor and unrelated fields
- **AND** the source and other entries retain their contents

#### Scenario: Cancel or reject an edit

- **WHEN** the reader cancels a draft or the plugin rejects it
- **THEN** the view file and source retain their original bytes

## RENAMED Requirements

- FROM: `### Requirement: Edit only an existing writable stored field`
- TO: `### Requirement: Edit an existing or unset writable stored field`
