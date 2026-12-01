## REMOVED Requirements

### Requirement: Read Rust function bodies at their relative indentation

**Reason**: The general source-range requirement covers body previews. **Migration**: A braced body uses the same
delimited-group rule as any other source range.

### Requirement: Read a whole Rust function at its relative indentation

**Reason**: The general source-range requirement covers whole functions. **Migration**: The first-line indentation rule
applies to every declaration, including functions.

## ADDED Requirements

### Requirement: Display node source relative to its indentation

For every source-backed node, the Source pane SHALL omit from later physical lines up to the leading spaces and tabs
omitted before the start of its range. A delimited group with its matching closer on its own line SHALL use that line's
indentation. File previews SHALL keep their original indentation. Wrapping, highlights and cursor positions SHALL follow
the displayed text and its original bytes.

#### Scenario: Select a documented struct

- **WHEN** a reader selects `Gauge` in the Rust gauge example
- **THEN** the doc comment, attribute, declaration and closing brace start in the first column and the fields are four
  spaces further right

#### Scenario: Select a nested Markdown item

- **WHEN** a reader selects a bullet whose marker starts two spaces into a line and whose continuation lines start four
  spaces in
- **THEN** the marker starts at column zero and the continuation lines start at column two
- **AND** selecting the file shows the original indentation

#### Scenario: Select an inline range

- **WHEN** a selection starts after code on an indented line
- **THEN** the preceding code contributes no indentation
- **AND** indentation already inside the first line of the selected range stays visible

#### Scenario: Select a delimited group

- **WHEN** a range starts with an opening brace, bracket or parenthesis and ends with its matching delimiter on a line
  of its own
- **THEN** the closer aligns with the opener and the interior keeps its indentation relative to the closer
- **AND** soft wraps preserve leading spaces and cursor movement and highlights stay aligned
