## ADDED Requirements

### Requirement: Read Rust function bodies at their relative indentation

The Source pane SHALL display a Rust function body relative to its base indentation. A closing brace on its own line
defines that indentation. Otherwise, the opening line's leading indentation defines it. On each subsequent physical
line, omit at most that much leading whitespace. Preserve relative indentation, syntax colors and cursor movement. Other
node previews SHALL retain their original indentation.

#### Scenario: Select a function body inside a module

- **WHEN** a reader selects the body of `write_entries` in the shift-log example
- **THEN** the opening and closing braces occupy the first column and the loop starts four columns to their right
- **AND** selecting the file shows the function's original indentation

#### Scenario: Read a wrapped body line

- **WHEN** a reader moves or pages across a wrapped line in a body
- **THEN** each displayed character retains the style of its original source bytes
- **AND** horizontal movement stops at the displayed start of the physical line
