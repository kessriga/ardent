## ADDED Requirements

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
