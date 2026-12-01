# Closing the property viewer

## MODIFIED Requirements

### Requirement: Leave the terminal usable

The browser SHALL give the shortcut footer’s space to the panes. From Explorer, Source or an outline node, q SHALL quit.
From property navigation, q SHALL close all inspection levels and return to the same node with its inline expansion
preserved. In a value editor, q SHALL enter text in standard or Vim Insert mode and preserve the draft in Vim Normal
mode. Ardent SHALL restore the terminal on quit, interruption or a reported terminal error.

#### Scenario: Quit from the outline

- **WHEN** the reader opens an outline and presses q
- **THEN** the command exits and the shell accepts and echoes input normally

#### Scenario: Close a nested property viewer

- **WHEN** a reader follows two property declarations from an inline row or the property modal, then presses q
- **THEN** the browser shows the same outline node and accepts outline navigation immediately
