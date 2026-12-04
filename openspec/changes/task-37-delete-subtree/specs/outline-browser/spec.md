## ADDED Requirements

### Requirement: Confirm deletion from the outline

The outline SHALL let the reader invoke deletion on an eligible selected node from the action picker or with the
remappable `outline.delete` shortcut (default `d`). Before writing, it SHALL ask whether to delete that node and all its
descendants and show its node path. Only an explicit confirmation SHALL submit the reviewed target and revision. After
successful deletion and sync the outline SHALL select the surviving parent.

#### Scenario: Cancel a deletion

- **WHEN** a reader opens deletion for an impl and cancels the confirmation
- **THEN** the selected impl remains available at its original path and the file retains its original bytes

#### Scenario: Select a surviving file root

- **WHEN** the reader confirms deletion of a top-level item and sync succeeds
- **THEN** the outline selects its file root, including when the file is now empty

#### Scenario: Leave a newly empty parent

- **WHEN** deletion selects an empty parent whose visibility setting hides empty nodes and the reader navigates away
- **THEN** the outline immediately hides the parent and skips it during subsequent navigation

#### Scenario: Source changes while confirmation is open

- **WHEN** the selected file changes externally before the reader confirms
- **THEN** Ardent reports a stale request and preserves the external edit

#### Scenario: Delete again after minimizing a completed action

- **WHEN** a reader minimizes a completed action log, selects an eligible node and presses `d`
- **THEN** the outline opens a fresh confirmation for that node

## MODIFIED Requirements

### Requirement: Create a child through an inline draft

The default outline key for Create child SHALL be `o`. Create child SHALL open a temporary draft row beneath the
selected parent when at least one child type is permitted. The row SHALL select the sole available type automatically or
offer an inline choice among permitted types. It SHALL show the arguments for the chosen type and focus the first
required field, if any. The draft SHALL stay local to the browser until the reader submits a complete request with
Enter.

#### Scenario: Name the function before committing the edit

- **WHEN** a reader invokes Create child on an inherent impl that permits only `rust.fn`
- **THEN** the draft appears under that impl with the name field focused
- **AND** typing `reset` and pressing Enter submits `create-node rust.fn reset` and selects the new child after sync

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
