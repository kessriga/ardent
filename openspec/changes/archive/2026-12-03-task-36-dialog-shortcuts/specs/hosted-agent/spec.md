## MODIFIED Requirements

### Requirement: Approve each plan before execution

For each request the agent SHALL first show a bulleted plan in execution order in a modal. Planning permits read-only
discovery. Each step SHALL name its action, arguments and target, including references to earlier results. The bottom of
the modal SHALL ask whether to accept the plan, with Yes and No choices. Only the reader's explicit Yes SHALL authorize
the exact steps, in order, at most once. Any change to the plan SHALL require fresh approval.

#### Scenario: Review two steps

- **WHEN** the reader asks to create `reset` with return type `u32` in the selected impl
- **THEN** the modal shows `create rust.fn reset` on that impl followed by `set declared-type u32` on the return child
  of the function from step one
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
