# Outline names

## MODIFIED Requirements

### Requirement: Display sibling positions

The ordinary outline label SHALL include the one-based dotted position for every sibling in a repeated label group
across all formats. A singleton's ordinary label SHALL be its original label. The browser SHALL display the ordinary
label by default and supply that same text as `$label` in a configured name.

#### Scenario: Read a nested list

- **WHEN** the reader expands a two-item list whose first item contains a one-item list
- **THEN** the outer list shows `item.1` and `item.2`, and the inner list shows `item`
- **AND** selecting each row shows the source for its node path

#### Scenario: Read repeated names

- **WHEN** two sibling headings are named Install and another is named Usage
- **THEN** the outline displays `Install.1`, `Install.2`, and `Usage` with the default presentation

### Requirement: Select a property row

With the outline focused, pressing `e` on a node with inline properties SHALL open them and select the first row. On a
node with no inline properties, the browser SHALL keep outline mode and preserve the row expansion state. In property
mode, Up/k and Down/j SHALL move among that node’s rows by default, including read-only rows. Ardent SHALL draw
read-only rows in gray and writable rows in the main text color. Esc SHALL return to outline mode on the same node with
its properties open.

#### Scenario: Select a deadline below a source property

- **WHEN** the reader presses `e` on a checkbox with hidden properties and an existing deadline
- **THEN** the cursor appears on the gray `checked` row and pressing `e` there leaves its value intact
- **AND** `j` selects the deadline in the main text color and Esc returns to the checkbox

#### Scenario: Reuse open rows

- **WHEN** the reader uses Tab to show properties before pressing `e`
- **THEN** the rows stay open and the cursor selects the first row

#### Scenario: Keep navigating on a node without inline rows

- **WHEN** the reader presses `e` on a node without inline properties
- **THEN** the selection stays on that node and the next outline navigation key works immediately
- **AND** the same behavior applies when a plugin supplies only non-inline properties

## ADDED Requirements

### Requirement: Format the outline row with a name template

The browser SHALL expand `name` once, substituting the ordinary label for `$label` and the rule's successful values for
named placeholders. It SHALL accept `$identifier`, braced names such as `${total-checked}`, and `$$` for a literal
dollar sign. The result SHALL affect only the outline row text. A malformed placeholder or a missing value SHALL produce
a diagnostic and display the entire ordinary label.

#### Scenario: Follow progress without renaming a heading

- **WHEN** the heading `# Installation steps` has three of five items checked and the rule uses
  `name: '$label [$checked_count/$task_count]'`
- **THEN** the outline shows `Installation steps [3/5]`, with the usual branch marker and selection behavior
- **AND** checking one more item shows `Installation steps [4/5]` at the same node path with the same resolved anchor
- **AND** the source preview still shows the heading line `# Installation steps`

#### Scenario: Read an empty section

- **WHEN** the same rule matches a heading with no checkbox descendants
- **THEN** its outline row ends in `[0/0]`

#### Scenario: Expand data once

- **WHEN** a node's ordinary label is `Install $HOME.2`, its `total-checked` is 3 and its template is
  `$label $$${total-checked}`
- **THEN** the outline displays `Install $HOME.2 $3`

#### Scenario: Limit the rendered name

- **WHEN** substitutions would expand the name beyond 64 KiB
- **THEN** the browser displays the ordinary label and reports the name length limit

#### Scenario: Recover from a misspelled property

- **WHEN** the template reads `$cheked_count` and that name has no value
- **THEN** the browser identifies the missing name and shows the ordinary label
- **AND** valid computed properties remain available under the node

### Requirement: Inspect computed properties

The browser SHALL show successful computed values with the matching node's inline properties whether or not the rule
specifies a name template. These rows SHALL be read-only.

#### Scenario: Inspect a count with the ordinary label

- **WHEN** a reader opens the properties of a heading with a checked count of 3 and no name template
- **THEN** the heading keeps its ordinary label and shows a read-only `checked_count: 3` row
