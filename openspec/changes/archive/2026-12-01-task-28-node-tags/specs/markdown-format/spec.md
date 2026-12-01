# Markdown type tags

## ADDED Requirements

### Requirement: Heading and checkbox type tags

The Markdown format plugin SHALL give each heading type `markdown.heading` and an integer `level` matching its source
heading level. It SHALL give each item with its own checkbox marker type `markdown.checkbox` and a boolean `checked`.
Plain items SHALL retain type `markdown.item`. These refinements SHALL preserve the structural outline.

#### Scenario: Inspect heading levels

- **WHEN** a reader inspects an ATX level-three heading and a setext level-two heading
- **THEN** each shows type `markdown.heading` and its own level, 3 and 2 respectively

#### Scenario: Inspect sibling items

- **WHEN** a list contains a checked item, an unchecked item and a plain item
- **THEN** the first two have type `markdown.checkbox` with values true and false respectively and the third has type
  `markdown.item` with no checkbox state
- **AND** all three retain their existing item paths and the first two still supply checkbox state to the markdown-task
  view and existing computed counts
