# Direct sibling movement

## ADDED Requirements

### Requirement: Move the selected subtree from the outline

The outline SHALL provide configurable commands for moving the selected subtree immediately after its next sibling or
before its previous sibling. The defaults SHALL be `Alt+j` and `Alt+k` respectively. A keypress SHALL submit the
permitted action directly without an action window or approval prompt, and successful sync SHALL reveal and select the
moved node at its resulting node path.

#### Scenario: Repeated moves with an expanded subtree

- **WHEN** a reader presses `Alt+j` twice on an expanded node with two following siblings
- **THEN** each press moves the entire subtree past one sibling, the cursor continues to identify that subtree after
  each sync, and neither press opens a dialog
- **AND** expanded rows follow their original nodes, including displaced siblings and descendants

#### Scenario: No sibling in the requested direction

- **WHEN** the reader presses `Alt+k` on the first sibling or `Alt+j` on the last sibling
- **THEN** the source and selection stay unchanged and no dialog opens

#### Scenario: Neighbor exists but placement is unavailable

- **WHEN** a shortcut would violate a grant or change the parsed parent of a node
- **THEN** the outline reports the unavailable move and keeps the source and selection intact

#### Scenario: Customize movement independently of navigation

- **WHEN** a reader rebinds the reorder commands and uses the configured keys
- **THEN** the new keys perform the move and sibling navigation continues to change selection without editing source
