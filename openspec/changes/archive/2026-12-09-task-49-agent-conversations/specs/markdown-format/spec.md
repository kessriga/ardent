# markdown-format delta

## MODIFIED Requirements

### Requirement: Expose written Markdown text as node content

The Markdown component SHALL supply its written text values as `system.node.content` on paragraphs, list items,
checkboxes, quotes and front matter. It SHALL preserve the text extraction for each kind and let the host use the Source
passage for nodes without their own text value.

#### Scenario: Read a checkbox's content

- **WHEN** the scanner reads `- [x] Calibration complete`
- **THEN** the checkbox supplies `Calibration complete` as `system.node.content` and `true` as
  `markdown.checkbox.checked`
