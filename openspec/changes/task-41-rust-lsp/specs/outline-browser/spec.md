## ADDED Requirements

### Requirement: Browse LSP commands by plugin

From the explorer or outline, the default `C` binding SHALL open a read-only Commands outline grouped by plugin package.
Readers SHALL be able to expand a plugin, select a command and use `p` to inspect its resolved properties, inherited
tags and declaring owners. Declared commands SHALL remain visible with a reason when the server is unavailable. Browsing
and selecting commands SHALL never execute them.

#### Scenario: Inspect Rust rename offline

- **WHEN** a reader presses `C` from the explorer, expands Rust, selects Rename and presses `p` while the server is
  offline
- **THEN** the Commands row shows the unavailable reason and the standard property inspector shows the inherited LSP
  contract
- **AND** closing the inspector and pressing Esc in Commands restores the original explorer selection without starting a
  rename

#### Scenario: Return to a source selection

- **WHEN** a reader opens Commands from a selected method, browses a plugin and presses Esc in Commands
- **THEN** Ardent restores the original source outline selection

### Requirement: Preview a semantic rename from the source outline

The default `r` binding on a source outline node SHALL open the new-name field before contacting the action host or
server. Submitting a name SHALL resolve the effective grant and prepare the rename for review. Approval SHALL apply the
reviewed edits through the shared action host. Canceling the prompt or preview SHALL leave all files untouched.

#### Scenario: Request and cancel a rename

- **WHEN** a reader selects a granted method, presses `r` and enters a valid new name
- **THEN** the reader sees the proposed declaration and caller edits before any source write
- **AND** canceling the preview preserves every file

#### Scenario: Inspect individual replacements

- **WHEN** a reader expands a rename step in the outline or in an agent plan
- **THEN** the review groups replacements by file and enclosing node, with selectable rows for the range's starting line
  and column, old text and new text
- **AND** files and targets start folded. Expanding a file shows its folded targets on first opening
- **AND** the reader can fold each file or target independently, navigate the visible rows and approve the same edit

#### Scenario: Rename is unavailable

- **WHEN** the server lacks rename support or the selected method has no effective rename grant
- **THEN** submitting a name reports why semantic rename is unavailable and leaves source unchanged
