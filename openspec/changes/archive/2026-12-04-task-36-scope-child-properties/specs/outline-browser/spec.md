## ADDED Requirements

### Requirement: Scope editable defaults to the named child

Both the expanded child in a tag definition and its dedicated property viewer SHALL list the editable defaults declared
by the child's type or its bases and any other property with a configured default for that parent and child. Configured
defaults SHALL include defaults inherited through the parent tag. Unrelated project properties SHALL be absent.

#### Scenario: An ordinary parameter list in a project with review tags

- **WHEN** a reader inspects the defaults for `#rust.fn → params` in a project that declares `review.priority`
- **THEN** the list includes `show-when-empty` and omits the unconfigured `review.priority`

#### Scenario: Clear a conditional default

- **WHEN** a reader clears a locally configured conditional default
- **THEN** the row shows the inherited value if one exists
- **AND** the row disappears if the child type does not declare the property and no inherited value exists
