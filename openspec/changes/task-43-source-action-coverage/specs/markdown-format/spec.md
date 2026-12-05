# Markdown source action coverage

## ADDED Requirements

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
title text SHALL offer its inherited `root.name` when the plugin can preserve the heading level, content and surrounding
structure. `markdown.heading.level` SHALL remain readable and absent from the editable choices on ATX and setext
headings.

#### Scenario: Set a checkbox and preserve its text

- **WHEN** the picker or an approved agent sets a newly created checkbox's `checked` to true
- **THEN** only the marker state changes, the checkbox keeps its text and node path, and a fresh sync reports true
- **AND** setting false restores an unchecked marker without changing its indentation, list delimiter or line ending

#### Scenario: Reject an edit to heading depth

- **WHEN** either caller lists actions on a heading with nested content
- **THEN** it can inspect the level and receives no offer to set it
- **AND** submitting `set-property level` directly, even through a project tag granting the property, preserves the
  entire file byte for byte
