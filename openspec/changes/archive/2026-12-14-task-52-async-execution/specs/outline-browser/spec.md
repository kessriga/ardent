# Spec Delta

## ADDED Requirements

### Requirement: Handle input while work is pending

While a document loads, sync runs or an external service stalls, the browser SHALL continue to handle resize and the
keys available in the active context. A reader SHALL be able to quit without waiting for a project lock, an unanswered
prompt or a stalled service. On exit Ardent SHALL restore the terminal and reap its language servers, including those
with outstanding requests.

#### Scenario: Navigate while a format plugin is busy

- **GIVEN** a project sync is scanning a large Rust file and a Markdown outline is open
- **WHEN** the reader selects another visible node and resizes the terminal
- **THEN** the browser shows that node and fits the new size before the scan completes

#### Scenario: Quit while another process holds the project lock

- **WHEN** the reader quits from Explorer while startup or a refresh waits for the project lock
- **THEN** Ardent restores the terminal and exits while the other process still holds the lock

#### Scenario: Quit with an unresponsive language server

- **GIVEN** the language server has stopped reading requests or replying to them
- **WHEN** the reader quits the browser with Ctrl+C
- **THEN** Ardent restores the terminal and exits without a reply
- **AND** the language server process has exited and Ardent has collected its exit status

### Requirement: Display only current document results

A delayed open or refresh SHALL update only the document and revision that the browser still expects. Completing an
obsolete request SHALL leave the current document, focus and input intact. Changes observed during a sync SHALL remain
eligible for refresh after that sync.

#### Scenario: Open a second file before the first finishes

- **WHEN** the reader requests `slow.rs`, then opens `notes.md` before the Rust document finishes loading
- **THEN** the browser displays `notes.md` and accepts navigation there
- **AND** a later success or failure for `slow.rs` neither changes focus nor replaces the Markdown document

#### Scenario: Save a second revision during refresh

- **WHEN** an editor changes an open file after sync has read it and before the browser receives the result
- **THEN** the browser eventually shows the latest successful outline with its matching source without another save
- **AND** an older result cannot replace that revision
