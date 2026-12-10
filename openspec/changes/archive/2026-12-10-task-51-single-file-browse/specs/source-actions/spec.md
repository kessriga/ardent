# Source actions delta

## ADDED Requirements

### Requirement: Edit a source node in single-file mode

From either single-file entry point, the outline edit binding SHALL follow the selected node's effective `edit-action`
and use its declared editor. An empty action SHALL leave the editor closed. Only source edits granted on that node and
supported by its format plugin SHALL be available.

#### Scenario: Edit the selected Rust function

- **WHEN** a reader selects a Rust function with the name edit action, presses `e`, changes the name and saves
- **THEN** the function name changes in the opened file and the refreshed outline and preview show the result
- **AND** the surrounding source is preserved and the edit creates no stored annotation

#### Scenario: Select a container without an edit

- **WHEN** the inspector shows an empty `edit-action` on a Rust parameter container and the reader presses `e` on that
  outline node
- **THEN** the node stays selected and no editor opens

### Requirement: Guard a single-file save

A save SHALL apply only to the file revision and node for which the edit was offered. The host SHALL verify the grant,
plugin support and structural effect of the proposed edit, and allow the calling view to validate the complete candidate
bytes before publication. If any check fails, the browser SHALL report the failure and preserve the file on disk.

#### Scenario: Another editor saves while a draft is open

- **WHEN** the reader opens a name edit, another editor changes the file, and the reader submits the draft
- **THEN** the browser reports a stale edit and the other editor's bytes remain on disk

#### Scenario: The caller rejects a valid source edit

- **WHEN** a caller opens a document with a validator and the candidate parses but fails the caller's validation
- **THEN** the reader sees the validation error and the original file stays intact

#### Scenario: Save from an embedded document

- **WHEN** a reader saves a permitted edit from another browser view and the candidate passes the caller's validation
- **THEN** the selected node's source changes in the actual file and the view can display the new outline and properties
