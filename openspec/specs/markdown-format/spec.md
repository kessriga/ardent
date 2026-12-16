# markdown-format Specification

## Purpose

Defines the packaged Markdown format plugin: its name, version, and default file patterns, which Markdown blocks become
nodes of the outline, their kinds and labels, and how headings nest.

## Requirements

### Requirement: Plugin identity

The packaged Markdown format component SHALL have the name `markdown` and the version `0.1.0`. Its default file patterns
SHALL be `*.md` and `*.markdown`.

#### Scenario: Stamp of a Markdown file

- **WHEN** a sync scans `README.md` with the installed Markdown component
- **THEN** the stamp of its structure file has `format: markdown` and `format_version: 0.1.0`

### Requirement: Headings

Each ATX heading and each setext heading SHALL be a node of the kind `heading`. Its label SHALL be the text of the
heading, without the `#` markers or the underline. An ATX heading SHALL have the level of its number of `#` markers. A
setext heading SHALL have level 1 when it is underlined with `=` and level 2 when it is underlined with `-`.

#### Scenario: Structure of the spec example

- **WHEN** a sync scans the Markdown example of the spec `ardent-schemas`, under "Structure nodes"
- **THEN** the paths, kinds, ranges, and fingerprints of its nodes equal those of the example

#### Scenario: Setext heading

- **WHEN** `guide.md` has a setext heading `Setup` underlined with `---`, followed by a paragraph and then by the ATX
  heading `## Usage`
- **THEN** the paragraph has the node path `guide.md#Setup/paragraph.1`
- **AND** the ATX heading has the node path `guide.md#Usage`

#### Scenario: Heading without text

- **WHEN** `notes.md` has a line `##` with no text after the marker
- **THEN** the line gives a node with the label `heading`

### Requirement: Nesting of headings

A heading SHALL contain the blocks after it up to the next heading with the same or a smaller level, by the rule
"Nesting by level" of the spec `outline`. A block before the first heading SHALL be a child of the root node.

#### Scenario: Skipped heading level

- **WHEN** `guide.md` has `# Guide`, then `### Details`, then `## Install`
- **THEN** `### Details` and `## Install` are both children of `# Guide`, with the node paths `guide.md#Guide/Details`
  and `guide.md#Guide/Install`

#### Scenario: Setext heading of level 1 inside an ATX section

- **WHEN** `guide.md` has `## Old`, then a setext heading `New` underlined with `===`, then a paragraph
- **THEN** `New` is a sibling of `Old`, and the paragraph has the node path `guide.md#New/paragraph.1`

### Requirement: Paragraphs

A paragraph SHALL be a node of the kind `paragraph` when it stands before the first heading of the file or directly in
the content of a heading, also of a heading inside a list item or a block quote. Every other paragraph, such as the text
of a list item, a block quote, or a setext heading, SHALL be part of the node that contains it and SHALL NOT be a node.

#### Scenario: Paragraph under a heading

- **WHEN** the heading `## Install` in `README.md` is followed by one paragraph
- **THEN** the paragraph has the node path `README.md#Install/paragraph.1`

#### Scenario: Text of a list item

- **WHEN** a list item in `README.md` is `- Download the binary.`
- **THEN** the outline has no `paragraph` node inside the item

#### Scenario: Heading inside a list item

- **WHEN** a list item in `README.md` holds the heading `## Note` and a paragraph below it
- **THEN** the paragraph is a node, with the node path `README.md#list.1/item.1/Note/paragraph.1`

### Requirement: Lists and items

Each list SHALL be a node of the kind `list`, and each list item SHALL be a node of the kind `item`, as a child of its
list. A list, code block, block quote, or table inside a list item SHALL be a child of that item.

#### Scenario: Nested list

- **WHEN** the second item of the first list under `## Install` in `README.md` holds a nested list with two items
- **THEN** the nested items have the node paths `README.md#Install/list.1/item.2/list.1/item.1` and
  `README.md#Install/list.1/item.2/list.1/item.2`

#### Scenario: Ordered list

- **WHEN** a list under `## Install` in `README.md` uses the markers `1.` and `2.`
- **THEN** it is a node of the kind `list`, and its items are nodes of the kind `item`

### Requirement: Code blocks

Each fenced code block and each indented code block SHALL be a node of the kind `code`, with the label `code`.

#### Scenario: Fenced code block with a language

- **WHEN** the heading `## Install` in `README.md` holds a code block that starts with the fence ```` ```sh ````
- **THEN** the code block has the node path `README.md#Install/code.1`

### Requirement: Block quotes and tables

Each block quote SHALL be a node of the kind `quote`, and each pipe table SHALL be a node of the kind `table`.

#### Scenario: Quote and table under a heading

- **WHEN** the heading `## Notes` in `README.md` holds a block quote and then a table
- **THEN** they have the node paths `README.md#Notes/quote.1` and `README.md#Notes/table.1`

### Requirement: Front matter

A YAML front matter block between `---` lines, or a TOML front matter block between `+++` lines, at the start of the
file SHALL be a node of the kind `front_matter`, as a child of the root node.

#### Scenario: YAML front matter

- **WHEN** `guide.md` starts with `---`, `title: Guide`, and `---`
- **THEN** the outline has the node `guide.md#front_matter.1` with the range of those three lines

### Requirement: Blocks that are not nodes

HTML blocks, thematic breaks, and link reference definitions SHALL NOT be nodes. Their text SHALL stay in the range of
the node that contains them.

#### Scenario: Thematic break under a heading

- **WHEN** the heading `## Notes` in `README.md` holds a paragraph, a line `---` that is a thematic break, and a second
  paragraph
- **THEN** `README.md#Notes` has two children, `paragraph.1` and `paragraph.2`, and the range of the heading includes
  the thematic break

### Requirement: Markdown syntax categories

The packaged Markdown format plugin SHALL identify ATX and setext heading syntax as headings, and inline code spans,
fenced code blocks and indented code blocks as code.

#### Scenario: Prose beneath a heading

- **WHEN** a reader opens a document with a heading followed by a paragraph containing an inline code span
- **THEN** the heading has the heading style, the code span has the code style, and the surrounding paragraph has the
  plain style

#### Scenario: Read a code block

- **WHEN** a reader selects a fenced or indented code block
- **THEN** its source has the code style throughout the block

### Requirement: Checkbox state on list items

The Markdown format plugin SHALL opt `checked` into inline display on a list item with its own task list marker. A
checked marker SHALL give the value `true` and an unchecked marker SHALL give `false`. The plugin SHALL omit the
property on plain list items.

#### Scenario: Compare checkbox items

- **WHEN** sibling items start with `- [x] Done` and `- [ ] Pending` and the reader opens properties on both
- **THEN** `item.1` shows `⚬ checked: true` and `item.2` shows `⚬ checked: false`

#### Scenario: Plain parent with a checked child

- **WHEN** a plain item contains a nested list with a checked item
- **THEN** only the checked item supplies `checked`, and opening properties on its parent adds no row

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

### Requirement: Remove an atomic Markdown subtree

The Markdown format plugin SHALL support deletion wherever it can remove a written node and its complete subtree in one
edit while preserving unrelated bytes and the surrounding outline. For ATX and setext headings it SHALL use the section
extent in the enclosing container, including content up to the next peer or higher-level heading or the end of that
container.

#### Scenario: Remove a section before its peer

- **WHEN** a caller deletes a section containing prose, a thematic break and a nested heading immediately before a peer
  section
- **THEN** the selected heading, all its section text and its descendants disappear
- **AND** the preceding content and the peer section retain their original bytes

#### Scenario: Remove the final section

- **WHEN** a caller deletes a final top-level setext section that extends to the end of the file
- **THEN** its title, underline and remaining section text disappear and the preceding section survives

#### Scenario: Remove an individual list item

- **WHEN** a caller deletes the middle item from a three-item bullet list
- **THEN** the list survives with the first and last items in their original order and with their original text

#### Scenario: Remove the last item before a paragraph

- **WHEN** a reader deletes the final item from a list with multiple items followed by blank lines and a paragraph
- **THEN** the remaining list and the paragraph stay separate, and the blank lines keep their original bytes

#### Scenario: Preserve the enclosing list item

- **WHEN** a caller deletes the heading in the first item of a two-item bullet list and the heading shares its final
  line ending with that item
- **THEN** the heading disappears, the first item keeps its line ending, and the second item retains its original bytes
  and parent

#### Scenario: Quoted headings use different spacing

- **WHEN** a caller deletes the first of two headings in the same quote and their quote markers use different spacing
- **THEN** the quote survives and the next heading retains its original line, including its marker and spacing

#### Scenario: Delete a quoted list item before its peer

- **WHEN** two items in a block quote use different spacing after the quote marker and the first item is deleted
- **THEN** the surviving item's complete line retains its original marker, spacing and line ending

### Requirement: Grant Markdown child types on their eligible parents

The packaged Markdown tags SHALL grant the child types below wherever a single insertion can produce a direct child
while preserving existing node parentage and source. Creation SHALL respect container prefixes, list markers, heading
depth, front matter placement and the surrounding line endings.

#### Scenario: Discover the Markdown parent and child pairs

- **WHEN** the reader or hosted agent inspects a Markdown parent
- **THEN** the concrete choices come from the corresponding row of this table

| Parent | Child types |
| --- | --- |
| File | heading, paragraph, list, code, quote, table, front_matter |
| Heading | heading, paragraph, list, code, quote, table |
| Quote, item or checkbox | heading, list, code, quote, table |
| List | item, checkbox |

- **AND** heading creation under a heading derives a child level from the parent and is unavailable beneath a level-six
  heading
- **AND** front matter creation requires the start of the file and the absence of existing front matter
- **AND** ordinary item or quote text belongs to its container and has no separate paragraph creation choice there

#### Scenario: Initialize a list and its first item

- **WHEN** a caller previews list creation on an eligible parent
- **THEN** preview requests the text on the required first item and identifies that item as its owner
- **AND** providing the text completes one list containing that item

#### Scenario: Create a checkbox in a list

- **WHEN** a caller selects `markdown.checkbox` on a list and supplies the item's text through preview
- **THEN** preview supplies the unchecked default without requesting a Boolean
- **AND** after confirmation, sync returns the direct child's node path with type `markdown.checkbox` and `checked`
  false
- **AND** the insertion preserves adjacent items and follows the list's indentation and marker style

### Requirement: Edit Markdown source properties

The Markdown plugin SHALL grant `markdown.checkbox.checked` on an item with its own task marker. A heading with editable
title text SHALL offer its inherited `system.root.name` when the plugin can preserve the heading level, content and
surrounding structure. `markdown.heading.level` SHALL remain readable and absent from the editable choices on ATX and
setext headings.

#### Scenario: Set a checkbox and preserve its text

- **WHEN** the picker or an approved agent sets a newly created checkbox's `checked` to true
- **THEN** only the marker state changes, the checkbox keeps its text and node path, and a fresh sync reports true
- **AND** setting false restores an unchecked marker without changing its indentation, list delimiter or line ending

#### Scenario: Reject an edit to heading depth

- **WHEN** either caller lists actions on a heading with nested content
- **THEN** it can inspect the level and receives no offer to set it
- **AND** submitting `set-property level` directly, even through a project tag granting the property, preserves the
  entire file byte for byte

### Requirement: Expose written Markdown text as node content

The Markdown component SHALL supply its written text values as `system.node.content` on paragraphs, list items,
checkboxes, quotes and front matter. It SHALL preserve the text extraction for each kind and let the host use the Source
passage for nodes without their own text value.

#### Scenario: Read a checkbox's content

- **WHEN** the scanner reads `- [x] Calibration complete`
- **THEN** the checkbox supplies `Calibration complete` as `system.node.content` and `true` as
  `markdown.checkbox.checked`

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

### Requirement: Reparent a Markdown subtree without a language server

The Markdown plugin SHALL support structural moves of complete sections between eligible parents and tracked Markdown
files when the written heading levels preserve the intended hierarchy. A move SHALL preserve subtree bytes and unrelated
content, allowing only necessary boundary separators. It SHALL reject a candidate that changes another block’s parent or
kind.

#### Scenario: Move a subsection between headings

- **GIVEN** `## Usage` contains a paragraph and a nested `### Examples` section under `# Guide`
- **WHEN** a reader moves Usage under `# Manual` in another tracked Markdown file with no language server
- **THEN** Usage and Examples appear together under Manual, with their original text and heading levels
- **AND** the following section in Guide keeps its original parent

#### Scenario: Move to a file root

- **WHEN** the destination root accepts a top-level heading and its file starts with front matter
- **THEN** moving a top-level section there leaves the front matter first and unchanged

#### Scenario: Reject an unintended change of parent

- **WHEN** inserting a heading would nest an existing neighboring section under it or make it a sibling of the requested
  parent
- **THEN** discovery omits that destination and a direct request leaves both files intact
