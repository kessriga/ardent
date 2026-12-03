## MODIFIED Requirements

### Requirement: Approve each plan before execution

For each request the agent SHALL first show a bulleted plan in execution order in a modal. Planning permits read-only
discovery. Each step SHALL name its action, arguments and target, including references to earlier results. The bottom of
the modal SHALL ask whether to accept the plan, with Yes and No choices. Only the reader's explicit Yes SHALL authorize
the exact steps, in order, at most once. Any change to the plan SHALL require fresh approval.

#### Scenario: Review two steps

- **WHEN** the reader asks to create `reset` with return type `u32` in the selected impl
- **THEN** the modal shows `create rust.fn reset` on that impl followed by `set return-type u32` on the function created
  in step one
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

### Requirement: Report the outcome of each action

Ardent SHALL commit and sync each approved action separately. Dependent steps SHALL use the actual node path and
revision from the preceding successful step. A failure SHALL stop execution, identify completed steps and report whether
the current edit reached disk.

#### Scenario: Complete the agreed example

- **WHEN** the reader accepts the two-step plan on an eligible inherent impl
- **THEN** both steps return the new function path
- **AND** source contains `fn reset() -> u32 {}` and the outline shows the written return type

#### Scenario: Source changes between steps

- **WHEN** creation succeeds and an external edit changes the file before the return action
- **THEN** Ardent preserves the external edit, reports that creation succeeded and that the second step failed its
  revision check

#### Scenario: Sync fails after a write

- **WHEN** Ardent commits an approved edit and the following sync fails
- **THEN** the reader sees that the source changed, further steps stop and retrying sync does not repeat the write
