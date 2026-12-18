# stored-view-properties Specification

## Purpose

Let a stored view plugin use facts from the source to choose which fields to show beneath an anchored node.

## Requirements

### Requirement: Supply the anchored node’s source context

For each stored view entry with a resolved anchor, an enabled stored view plugin that exports inline properties SHALL
receive the entry’s validated fields, the target file’s format plugin name, and the target node’s source properties from
the current outline revision. The source properties SHALL exclude contributions from view plugins.

#### Scenario: A component distinguishes siblings

- **WHEN** a test view plugin returns the format name and the value of a source property for an entry anchored to the
  second of two nodes with different values
- **THEN** opening that node’s inline properties shows its format and its own value
- **AND** the first node shows no contribution from that entry

### Requirement: Display optional contributions

Ardent SHALL append the plugin’s inline properties to the source properties of the node selected by the resolved anchor.
An orphan, a disabled or missing plugin, or a stored view plugin without the optional export SHALL contribute no inline
rows to that node. Source properties SHALL remain available.

#### Scenario: A stored view plugin has only the base interface

- **WHEN** the reader opens properties on a node with source properties and an entry from an enabled plugin that
  implements only the base stored view interface
- **THEN** the reader sees the source properties and no inline rows from that plugin

#### Scenario: An orphan has no target

- **WHEN** sync leaves an entry orphaned and the reader opens properties on another node with the same label
- **THEN** that node shows none of the orphan’s properties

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

### Requirement: Serialize property saves under the project lock

The host SHALL hold the exclusive project lock from the time it rereads the edit target until it atomically replaces the
view file. The host SHALL also check the file revision immediately before replacement. A writer outside the lock can
lose a change it saves between that check and replacement.

#### Scenario: Two browsers edit the same deadline

- **WHEN** two browsers start editing the same deadline and the first saves a new value before the second acquires the
  lock
- **THEN** the second reports the conflict, retains its draft and leaves the first browser’s value on disk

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

### Requirement: Check rules against proposed stored values

A view plugin SHALL be able to contribute rules on its mixins through its manifest's `tags` map using the project rule
syntax. For an edit of a stored property, Ardent SHALL check the action's preconditions and validate the plugin-accepted
candidate with all effective invariants before saving. A failed edit SHALL preserve every entry and leave an absent view
file absent.

#### Scenario: An individually valid date would reverse the interval

- **GIVEN** a mixin supplies a stored end date and a rule comparing it with an inherited start date
- **WHEN** the plugin accepts the draft date but it precedes the start
- **THEN** the reader sees the rule message and the node path and the old end date remains
- **WHEN** the reader saves a permitted date
- **THEN** reopening shows the new date on the same entry with its original identity and unrelated fields intact

#### Scenario: Reject the first value

- **WHEN** the first proposed stored value on a node violates a project rule
- **THEN** the rejected edit creates no view entry and leaves the source unchanged
