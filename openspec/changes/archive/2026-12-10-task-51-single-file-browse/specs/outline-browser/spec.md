# Outline browser delta

## ADDED Requirements

### Requirement: Open one explicit file

In an interactive terminal, `ardent browse <file>` SHALL open the named file at its file node, using a single-file
outline and source preview. It SHALL bypass project discovery, tracking and sync. The command SHALL report a file or
scan error for the requested path if it cannot open the document.

#### Scenario: Open a file outside a project

- **WHEN** a reader runs `ardent browse notes.rs` beside a Rust file outside any Ardent project
- **THEN** the browser opens its outline directly and selecting a function previews that function's source
- **AND** closing the browser leaves no `.ardent/` directory

#### Scenario: Explicitly open an ignored file

- **WHEN** a reader opens an ignored file by absolute path inside a project that also tracks other files
- **THEN** the browser opens only the requested file without listing siblings or running project sync
- **AND** inspecting its nodes offers no project tag assignment and creates no structure or stored view entry

#### Scenario: Omit the file argument

- **WHEN** a reader runs either `ardent` or `ardent browse` from a project directory
- **THEN** the browser opens the project explorer with its tracked files

### Requirement: Select a format for an explicit file

The CLI SHALL use the matching user-installed format plugin even inside a project. It SHALL match manifest file patterns
with the file's parent as the root. When no format matches or several formats match, it SHALL report the path and the
selection problem. For an ambiguous match it SHALL name the matching formats.

#### Scenario: A project pins another copy

- **WHEN** the user-installed Rust format matches a file and its enclosing project pins a different Rust package
- **THEN** explicit browsing uses the user copy's outline and properties

#### Scenario: The format cannot be selected

- **WHEN** no user-installed format matches the file
- **THEN** the command reports the missing match and leaves the file intact
- **WHEN** two user-installed formats match
- **THEN** the command identifies both formats and leaves the file intact

### Requirement: Inspect one source file from another view

An existing browser view SHALL be able to open the single-file document in the running browser, supplying its path and a
known format plugin. Both entry points SHALL derive node paths, preview ranges, properties and edit targets from the
same source bytes.

#### Scenario: Open a document from a browser view

- **WHEN** a view opens a file with a known format, regardless of project tracking rules, and the reader selects a
  source node
- **THEN** its preview shows the selected passage in the actual file and `p` shows the format properties for that node
- **AND** the same source edits are available as when opening that file directly with that format
