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

Every `#markdown.list` SHALL inherit the read-only CEL integers `checked-count` and `item-count` from
`#utils.check-counter`. They SHALL count checked and total direct children that supply the Boolean
`utils.checkbox.is-checked` from their source marker. The label SHALL apply the literal template
`$label [${checked-count}/${item-count}]` when `item-count` is nonzero and show the ordinary label otherwise.

#### Scenario: Mixed, nested and empty checklists

- **WHEN** a list contains a checked task, two unchecked tasks and a plain bullet containing its own checked task
- **THEN** the outer list displays `[1/3]` and the inner list displays `[1/1]`
- **WHEN** the reader unchecks the outer task
- **THEN** the outer list displays `[0/3]` at the same node path
- **AND** a list containing only plain bullets keeps its ordinary label

#### Scenario: Preserve list identity when checkbox membership changes

- **WHEN** a reader adds the first direct checkbox or removes the last one
- **THEN** the list retains its type, node path and list actions
- **AND** a project tag that also supplies a property named `checked` has no effect on the count

### Requirement: Explain heading depth with a format function

The Markdown heading's read-only integer `level` SHALL declare the CEL formula `markdown.headingLevel(node)`. The plugin
SHALL use the same heading syntax that determines outline nesting.

#### Scenario: Inspect and refresh a heading

- **WHEN** a reader inspects `level` on a heading with a dash underline
- **THEN** the value is 2 and its formula is `markdown.headingLevel(node)`
- **WHEN** the heading changes to a fourth-level ATX heading
- **THEN** the refreshed property and calls from project formulas both return 4
