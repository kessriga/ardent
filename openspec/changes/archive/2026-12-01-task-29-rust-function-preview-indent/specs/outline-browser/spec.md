## MODIFIED Requirements

### Requirement: Read Rust function bodies at their relative indentation

The Source pane SHALL display a Rust function body relative to its base indentation. A closing brace on its own line
defines that indentation. Otherwise, the opening line's leading indentation defines it. On each subsequent physical
line, omit at most that much leading whitespace. Preserve relative indentation, syntax colors and cursor movement. File
previews SHALL retain their original indentation.

#### Scenario: Select a function body inside a module

- **WHEN** a reader selects the body of `write_entries` in the shift-log example
- **THEN** the opening and closing braces occupy the first column and the loop starts four columns to their right
- **AND** selecting the file shows the function's original indentation

#### Scenario: Read a wrapped body line

- **WHEN** a reader moves or pages across a wrapped line in a body
- **THEN** each displayed character retains the style of its original source bytes
- **AND** horizontal movement stops at the displayed start of the physical line

## ADDED Requirements

### Requirement: Read a whole Rust function at its relative indentation

When previewing a Rust function definition or signature, the Source pane SHALL omit up to the first source line's
leading indentation from each subsequent physical line. It SHALL preserve the relative indentation of nested code,
syntax highlighting and cursor navigation.

#### Scenario: Select a function nested in two modules

- **WHEN** a reader selects `morning::entries` in the shift-log example
- **THEN** the function declaration and final brace start at column zero, the array brackets at column four, and each
  entry at column eight
- **AND** selecting the file shows the original eight-space indentation of the function

#### Scenario: Select an annotated trait method signature

- **WHEN** a selected Rust method signature starts with an indented attribute
- **THEN** the attribute and declaration align as they did in the file, with the attribute at the left edge
