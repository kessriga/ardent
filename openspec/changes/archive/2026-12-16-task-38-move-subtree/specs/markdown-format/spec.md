## ADDED Requirements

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
