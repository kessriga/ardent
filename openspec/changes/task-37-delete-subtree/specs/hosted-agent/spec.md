## ADDED Requirements

### Requirement: Approve and execute a delete step

A hosted plan MAY request `delete-node` with an empty argument list on an eligible node. Review SHALL identify the
target and the scope of the whole subtree. Approval SHALL authorize that exact step once without a second prompt. The
result SHALL identify the surviving parent after sync. A later step SHALL act only on the node the reader reviewed or
the referenced step result.

#### Scenario: Use the surviving parent

- **WHEN** a reader approves deletion of a Rust method and a later permitted step targeting that deletion's result
- **THEN** execution deletes the method without a separate confirmation and resolves the result to the containing impl

#### Scenario: Show the parent after an approved deletion

- **WHEN** a hosted deletion syncs successfully in the displayed file
- **THEN** the outline selects and reveals its surviving parent, even if a later plan step fails

#### Scenario: A path is reused by another sibling

- **WHEN** a plan deletes the first of three identically named sections and another step names the former first section
  or one of its descendants by its pre-deletion path
- **THEN** Ardent prevents that step from acting on the sibling that now occupies the path

#### Scenario: Reject an invalid plan

- **WHEN** an agent supplies an argument for delete or tries to execute a deletion outside the reader-approved plan
- **THEN** Ardent rejects the request without writing source

## MODIFIED Requirements

### Requirement: Approve each plan before execution

For each request the agent SHALL first show a bulleted plan in execution order in a modal. Planning permits read-only
discovery. Each step SHALL name its action, arguments and target, including references to earlier results. The bottom of
the modal SHALL ask whether to accept the plan, with Yes and No choices. Only the reader's explicit Yes SHALL authorize
the exact steps, in order, at most once. Any change to the plan SHALL require fresh approval.

#### Scenario: Review two steps

- **WHEN** the reader asks to create `reset` with return type `u32` in the selected impl
- **THEN** the modal shows `create-node rust.fn reset` on that impl followed by `set-property return-type u32` on the
  function created in step one
- **AND** the source remains identical while the question is open and after No, `q` or Esc

#### Scenario: Refuse an unapproved write

- **WHEN** an agent requests a write before approval, substitutes `u64` after approval of `u32`, or repeats an already
  executed step
- **THEN** Ardent refuses that request and preserves the current source
- **AND** a revised plan can run only after the reader sees and accepts it

#### Scenario: Close an agent request

- **WHEN** the reader presses the default outline key `g`
- **THEN** Ardent opens Ask agent or restores the pending request
- **AND** in the request and clarification fields `q` enters text and Esc closes the window
- **AND** pressing `q` during planning cancels the request, and pressing it during review dismisses the unapproved plan

#### Scenario: Return to the outline during an approved edit

- **WHEN** the reader presses `q` while the agent executes an approved plan
- **THEN** the outline regains focus and the approved work continues
- **AND** the reader can return with `g`, read the outcome and dismiss it with `q`
