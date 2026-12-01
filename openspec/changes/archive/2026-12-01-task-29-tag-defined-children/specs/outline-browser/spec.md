# Preview of a tag-defined child

## MODIFIED Requirements

### Requirement: Read the selected source range

For a source-backed node, the browser SHALL display its half-open byte range from source bytes matching the structure’s
content hash. Selecting a child with no corresponding source SHALL leave the preview empty. The reader SHALL be able to
scroll a passage that exceeds the preview area. The browser SHALL render control characters in source text and labels
safely.

#### Scenario: Select one of two passages

- **WHEN** a reader selects a paragraph after a multibyte character in a file containing two paragraphs
- **THEN** the preview shows the selected paragraph from its first byte through the byte before its end, excluding the
  adjacent paragraph

#### Scenario: A source file no longer matches its structure

- **WHEN** a file has a syntax error and sync retained its last good structure
- **THEN** the browser identifies the file and reports the error, withholds its stale preview, and lets the reader open
  another tracked file
- **AND** the reader can page through the full diagnostic on a narrow terminal

#### Scenario: Select a project child after reading the function body

- **WHEN** a reader selects `body` and then the adjacent `review` child contributed by a project tag
- **THEN** the browser selects `review` and clears the source preview
- **AND** selecting `body` again restores its Rust source
