# Outline browser

## ADDED Requirements

### Requirement: Keep a message bar below the browser panes

The browser SHALL reserve a full-width message bar whenever the terminal has at least two rows. The bar SHALL show
creation progress, validation errors and refresh failures.

#### Scenario: An operation finishes

- **WHEN** the current operation finishes and no message remains
- **THEN** the empty bar stays visible below the panes

### Requirement: Create a child through an inline draft

Create child SHALL open a temporary draft row beneath the selected parent when at least one child type is permitted. The
row SHALL select the sole available type automatically or offer an inline choice among permitted types. It SHALL show
the arguments for the chosen type and focus the first required field, if any. The draft SHALL stay local to the browser
until the reader submits a complete request with Enter.

#### Scenario: Name the function before committing the edit

- **WHEN** a reader invokes Create child on an inherent impl that permits only `rust.fn`
- **THEN** the draft appears under that impl with the name field focused
- **AND** typing `reset` and pressing Enter submits `create rust.fn reset` and selects the new child after sync

#### Scenario: Choose among permitted types

- **WHEN** several child types are permitted
- **THEN** the draft offers those types and displays the chosen type's arguments in declaration order
- **AND** choosing a type with no required arguments leaves it ready for Enter without writing source

#### Scenario: Correct a duplicate name

- **WHEN** the Rust plugin rejects the submitted name because the selected impl already contains it
- **THEN** the message bar shows the reason, the name stays selected for correction, and the source pane keeps its
  contents and minimized state

#### Scenario: Cancel a draft

- **WHEN** a reader presses Escape while choosing a type or editing the draft
- **THEN** the draft disappears, the parent is selected and the source file keeps its original bytes

#### Scenario: Inspect a trait impl

- **WHEN** the selected trait impl has no permitted child types
- **THEN** Create child is unavailable and no draft appears
