# Spec Delta

## ADDED Requirements

### Requirement: End stalled agent requests safely

Cancelling a planning request SHALL let the reader return to the outline without a reply. Ardent SHALL ignore later
messages for that request and clean up any child process used only by it. On browser exit Ardent SHALL stop and reap all
agent subprocesses it owns, including those starting up or finishing cancellation.

#### Scenario: A cancelled planner replies during the next request

- **WHEN** the reader presses `q` during planning and submits another question before the old planner replies
- **THEN** the old reply cannot add a turn, replace the current question or present an edit for approval
- **AND** the cancelled request leaves source files and authored views unchanged

#### Scenario: Return to the outline without cancelling

- **WHEN** the reader hides Ask agent with Esc while awaiting a reply
- **THEN** the pending question keeps its original target and the reader can reopen the same exchange
- **AND** Ardent delivers the reply once without taking focus from the outline

#### Scenario: Quit while an agent process is unresponsive

- **GIVEN** an agent startup probe or request has stopped reading its input or producing output
- **WHEN** the reader quits the browser
- **THEN** Ardent restores the terminal and exits without requiring the agent to respond
- **AND** the owned agent processes have exited and Ardent has collected their exit statuses
