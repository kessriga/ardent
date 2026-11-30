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

### Requirement: Use a fixed Vim preset for property values

Both Vim property editors SHALL open in Normal, indicate the active mode, and show a block cursor in Normal and a
vertical bar in Insert. Normal SHALL support `w`, `e`, `b`, `i`, `I`, `a`, `A`, `c`, `d`, `x` and `r` as described
below. Enter SHALL submit in either mode and keep rejected values editable. Esc SHALL leave Insert, cancel a pending
command, or discard the draft from idle Normal.

#### Scenario: Insert at the intended position

- **WHEN** the reader chooses `i`, `I`, `a` or `A` in Normal mode
- **THEN** Insert starts before the cursor, at the first nonblank, after the cursor or at the end, respectively
- **AND** typing `m z` inserts those literal characters without resizing or folding

#### Scenario: Move across words

- **WHEN** a reader places the cursor on the first character of `pay bill`
- **THEN** `w` moves to the start of `bill`, `e` there moves to its end, and `b` returns to its start

#### Scenario: Change or delete a word

- **WHEN** the cursor is on the first character of `pay bill` and the reader types `dw`
- **THEN** the draft contains `bill` and the editor stays in Normal mode
- **AND** starting at the same position, `cw` enters Insert and leaves the space before `bill` intact

#### Scenario: Cancel an unfinished operator

- **WHEN** the reader types `d` or `c` in Normal mode and presses Esc before a motion
- **THEN** the pending operation clears and the draft stays open in Normal mode

#### Scenario: Correct one character

- **WHEN** a reader opens the formula `21` in Vim Normal mode and types `xr4`
- **THEN** the draft contains `4` and the block cursor rests on it
- **AND** pressing `i` shows a vertical bar before `4` and Esc restores the block cursor
- **AND** `x` and `r` operate on one grapheme and preserve line breaks
- **AND** pressing Esc after `r` leaves the text intact and the draft open in Normal mode

## ADDED Requirements

### Requirement: Format the outline row with a name template

The browser SHALL expand string properties, including `name`, once. Each placeholder SHALL refer to the ordinary label
or a property of the same node. It SHALL accept `$identifier`, braced names such as `${total-checked}`, and `$$` for a
literal dollar sign. A custom name SHALL appear in its property row and as the outline label. A malformed placeholder or
a missing value SHALL produce a diagnostic. A failed name SHALL leave the ordinary outline label visible.

#### Scenario: Follow progress without renaming a heading

- **WHEN** the heading `# Installation steps` has three of five items checked and the rule uses
  `name: '$label [$checked_count/$task_count]'`
- **THEN** the outline shows `Installation steps [3/5]`, with the usual branch marker and selection behavior
- **AND** checking one more item shows `Installation steps [4/5]` at the same node path with the same resolved anchor
- **AND** the source preview still shows the heading line `# Installation steps`

#### Scenario: Read an empty section

- **WHEN** a heading with its own progress name has no checkbox items in its section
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

### Requirement: Edit property definitions on the selected node

The browser SHALL show each configured formula, string and name in the node's inline properties. On a string property,
`e` SHALL open its unexpanded text in place. On a formula, `e` SHALL open its CEL source in a modal above the browser.
The browser SHALL center the formula editor, apply the configured property editing preset, and show editing shortcuts in
its bottom border. Saving SHALL persist only that definition on that node and refresh its values. Canceling SHALL
discard the draft.

#### Scenario: Edit a heading name in place

- **WHEN** the reader presses `e` on the `name` row for the evening East ladder
- **THEN** the row shows its template with editable placeholders
- **AND** saving a different template changes the evening heading's display and leaves the morning heading's name intact

#### Scenario: Repair a formula

- **WHEN** a configured count has a CEL error and the reader presses `e` on its row
- **THEN** a floating editor opens with the formula that failed and only the property name in its title
- **AND** in Vim, the bottom border shows one dash after the left corner, then `NORMAL` or `INSERT` before the shortcuts
- **AND** saving a valid formula refreshes its value and any name that uses it
