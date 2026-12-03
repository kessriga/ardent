## ADDED Requirements

### Requirement: Edit defaults on a child in the tag catalog

In a tag definition’s `children` list, `p` on a named child SHALL open its property defaults. The title SHALL identify
both the parent tag and the child. Saving a field SHALL persist the value on that tag and named child. Clearing a field
SHALL remove its local default. Editing a stale field SHALL preserve the newer value and report the conflict.

#### Scenario: Show empty function parameters from the tag definition

- **WHEN** the reader opens `rust.fn properties`, expands `children`, selects `params`, presses `p` and saves
  `show-when-empty` as true
- **THEN** the empty parameter lists appear under matching functions with no explicit override, including after
  reopening the project
- **AND** Esc returns to the selected child

### Requirement: Distinguish declaration editors by their borders

A bordered property viewer SHALL use distinguishable border colors for a concrete node, a tag definition and a property
declaration. A child-default editor SHALL use the tag-definition color. During an edit the color SHALL reflect the
definition being edited. The title SHALL continue to identify the subject.

#### Scenario: Navigate between editing scopes

- **WHEN** a reader opens a function’s properties, inspects its tag, then inspects a property declaration
- **THEN** the border changes at each level and going back restores the previous color
