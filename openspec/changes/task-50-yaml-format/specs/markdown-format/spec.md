# Markdown format

## ADDED Requirements

### Requirement: Share list item presentation across formats

Markdown list items, including checkboxes, SHALL receive the `#utils.li` declarations while retaining their format type,
source properties and existing node paths. The index SHALL count all items in their immediate list and start again
inside each nested list.

#### Scenario: Mix plain items and checkboxes

- **WHEN** a Markdown list contains a plain item followed by a checkbox with a singleton sublist
- **THEN** the reader sees `item.1` and `item.2` in the outer list and `item.1` in the inner list with default
  presentation
- **AND** the checkbox retains its `checked` value and its stored view entry at the same node path
- **AND** changing the checkbox state preserves its index

### Requirement: Show progress on Markdown checklists

Every `#markdown.list` SHALL inherit `#utils.check-counter`. Its label SHALL append `[checked/total]` when it has
checkboxes among its direct children and use the ordinary label otherwise. The inspector SHALL expose both counts as
read-only integers. Each `#markdown.checkbox` SHALL supply the Boolean `utils.checkbox.is-checked` from its own source
marker. A project property with the same short name as the source property SHALL leave both counts unchanged.

#### Scenario: Mixed, nested and empty checklists

- **WHEN** a list contains a checked task, two unchecked tasks and a plain bullet containing its own checked task
- **THEN** the outer list displays `[1/3]` and the inner list displays `[1/1]`
- **WHEN** the reader unchecks the outer task
- **THEN** the outer list displays `[0/3]` at the same node path
- **AND** a list containing only plain bullets keeps its ordinary label
