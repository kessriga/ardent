# Reorder Markdown siblings

## ADDED Requirements

### Requirement: Reorder every source-backed Markdown sibling sequence

The Markdown format plugin SHALL support all sibling placements that preserve node kinds, parentage and contents. These
include heading sections, outlined paragraphs, lists, fenced and indented code blocks, quotes, and pipe tables at the
file root or inside their enclosing heading, quote or list item. Ordered, unordered and checkbox items SHALL move with
their markers and nested contents.

#### Scenario: Reorder mixed blocks

- **WHEN** a reader moves a table before a fenced code block under a heading, or places an outlined paragraph after a
  quote
- **THEN** the blocks change places as requested and keep their enclosing heading, contents, indentation and line
  endings

#### Scenario: Move a complete section

- **WHEN** a reader moves an ATX or setext section containing prose, a thematic break and a nested heading before a peer
- **THEN** all its source moves with it, including the thematic break that has no outline node

#### Scenario: Move a nested checklist item

- **WHEN** a marked item with a nested list moves past a plain item in the same list inside a quote
- **THEN** its checkbox state, text and nested items follow it, and both items retain the correct quote prefixes and
  list indentation

#### Scenario: Reject a placement that changes the document structure

- **WHEN** a placement would displace YAML or TOML front matter from the file start, merge distinct blocks, or nest a
  formerly sibling heading under its neighbor
- **THEN** Ardent rejects the placement and the Markdown source stays byte-for-byte identical
