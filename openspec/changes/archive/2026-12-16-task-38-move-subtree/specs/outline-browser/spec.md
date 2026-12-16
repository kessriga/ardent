## ADDED Requirements

### Requirement: Choose and review a new parent from the outline

The outline SHALL show eligible destination node paths for the selected subtree and open the shared review before
reparenting. Review SHALL identify the source, destination, resulting path, warnings, visibility reasons and every
replacement grouped by file. Successful sync SHALL reveal the destination outline and select the moved node. Sibling
shortcuts SHALL retain their direct behavior.

#### Scenario: Review a cross-file Rust move

- **WHEN** a reader runs `>rust.move` from the command menu and chooses a tracked module root
- **THEN** the review shows removal, insertion, affected callers and any access changes before approval
- **AND** after approval and sync the destination file opens with the moved declaration selected

#### Scenario: Cancel while resolution is pending

- **WHEN** a reader dismisses the destination picker, cancels preparation or declines review
- **THEN** the original selection remains available and a late provider response cannot write files

#### Scenario: Reorder instead of reparenting

- **WHEN** a reader presses `Alt+j` or `Alt+k` with an eligible neighboring sibling
- **THEN** the subtree changes sibling position without opening a destination picker or requesting semantic review
