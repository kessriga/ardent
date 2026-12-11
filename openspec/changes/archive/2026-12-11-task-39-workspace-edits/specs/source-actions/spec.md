## ADDED Requirements

### Requirement: Prepare plugin actions through a shared contract

Create, set and semantic rename SHALL use the same contract for declaration, discovery and preparation. An offer SHALL
identify its stable action ID, target, typed arguments and result. Given valid arguments and a snapshot, preparation
SHALL return outstanding properties or a verified edit with the resulting node path. Preparation and cancellation SHALL
preserve all project files.

#### Scenario: Discover and prepare a rename

- **WHEN** a caller discovers the test provider's `rust.rename` on `Engine::reset`
- **THEN** the offer identifies the target and required string argument `new-name`
- **AND** preparing `restart` returns the declaration's projected node path and replacements in the declaration and
  caller files
- **AND** submitting an argument of the wrong type fails before a write

#### Scenario: Retain the structural action interface

- **WHEN** a caller previews `create-node` and supplies the outstanding properties for a child
- **THEN** the completed preview returns the child's node path for a subsequent `set-property` request
- **AND** both actions retain their existing selectors, validation and write limits

### Requirement: Limit each workspace edit to its action grant

The host SHALL check the selected declaration's grant and each replacement's path and range. A semantic rename grant
SHALL cover the declaration and its resolved references in existing files within the configured project source scope,
including files without an outline. An unauthorized replacement SHALL reject the entire action.

#### Scenario: Review a resolved caller without an outline

- **WHEN** a granted rename changes a declaration and a resolved call in an eligible file without an outline
- **THEN** review includes both files, and approval permits both replacements without a separate grant on the caller
- **AND** a call to a different method with the same spelling keeps its original bytes

#### Scenario: Reject an excluded caller or a revoked grant

- **WHEN** the proposed rename also edits an excluded path, or the declaration loses its grant before approval
- **THEN** Ardent identifies the rejected path or grant and leaves every file as it was

#### Scenario: The provider supports an action without an owner grant

- **WHEN** a provider supports the selected node but its resolved type and tags do not declare the workspace action
- **THEN** neither caller offers that action, and a request naming its ID cannot prepare or publish it

#### Scenario: An edit includes an unrelated caller

- **WHEN** a provider proposes a replacement outside the declaration and references independently resolved for the
  selected node, even if the old text matches
- **THEN** the host rejects the entire edit before offering it for approval

#### Scenario: A tag assignment is stale

- **WHEN** a selected node has a stale tag assignment and a workspace provider is registered
- **THEN** the node keeps actions granted independently by its type, subject to its instance restrictions
- **AND** the stale assignment grants no workspace action

### Requirement: Inspect replacements from either caller

The outline and hosted agent SHALL show the same prepared replacements before approval. Each replacement SHALL identify
the file, the enclosing node when available, the position and the old and new text. Files without an outline SHALL use
line locations.

#### Scenario: Compare a rename requested from the outline and agent

- **WHEN** each caller previews the same rename at the same revision
- **THEN** each shows the same declaration under its node path and each resolved call at its location, including calls
  in a file without an outline
- **AND** cancellation from either caller preserves the files

### Requirement: Bind approval to the prepared edit and its resolution inputs

Approval SHALL authorize the exact prepared replacements once. Before publishing, the host SHALL recheck affected file
revisions, permissions and the inputs that could change the set of resolved callers, including file membership. If any
check fails or freshness cannot be established, the host SHALL require a new preview before writing any part of that
action.

#### Scenario: A new caller makes the displayed rename incomplete

- **WHEN** a reader previews a declaration and a caller, then adds a new source file with another resolved caller
- **THEN** approval reports a stale rename and leaves all three files untouched
- **AND** a fresh preview includes both callers, and accepting it writes exactly the replacements shown

#### Scenario: An existing file gains a reference

- **WHEN** a file with no displayed replacements changes in a way that could affect resolution
- **THEN** approval requires fresh review even if every displayed range still matches

#### Scenario: Publish the reviewed answer

- **WHEN** the provider would return different replacements on a second rename request but the reviewed snapshot and
  grants still match
- **THEN** approval publishes the reviewed edits without issuing a second rename request

### Requirement: Recover an interrupted workspace edit

The host SHALL report applied, failed and skipped replacements by file and location. After an interrupted publication,
recovery SHALL recognize completed writes, finish pending approved edits only while their inputs and permissions still
match, and preserve intervening edits. An unresolved conflict SHALL identify the affected files and retain the recovery
record.

#### Scenario: Resume after the first file reaches disk

- **WHEN** the declaration reaches disk and Ardent stops before it writes the caller
- **THEN** recovery recognizes the declaration, writes the pending caller once if its inputs still match, and syncs
- **AND** running recovery again leaves both files unchanged

#### Scenario: An editor changes the pending caller

- **WHEN** an external editor changes the caller after the declaration reaches disk but before recovery
- **THEN** Ardent reports the applied declaration and the conflicting caller, identifies remaining edits as skipped and
  preserves the external edit and recovery record

#### Scenario: An editor adds a source file during recovery

- **WHEN** a new in-scope source file changes the resolution inputs between publication and recovery
- **THEN** sync names the new file, reports the completed and skipped replacements, and retains the approval

#### Scenario: The reader undoes a published replacement before recovery

- **WHEN** an edit stops after publishing a file and an editor restores its original text
- **THEN** sync reports the file as a conflict and preserves the restored text and all pending files

#### Scenario: The filesystem cannot publish while preserving a concurrent save

- **WHEN** the filesystem cannot replace the reviewed file and safely detect and preserve a competing save
- **THEN** publication stops and reports the affected file

#### Scenario: Sync fails after the final replacement

- **WHEN** all replacements reach disk and sync fails
- **THEN** the outcome identifies every replacement as applied and reports the sync error separately
- **AND** retrying sync leaves the published source intact
