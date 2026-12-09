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
