# Hosted agent delta

## MODIFIED Requirements

### Requirement: Start a session in the open project

Ardent SHALL allow a reader to start a Codex session from the outline using an eligible ChatGPT account without an API
key. Each new exchange SHALL capture the selected outline context, node path and observed source revision at submission.
Modal follow-ups SHALL use the exchange target even if the reader moves the outline selection. The host SHALL validate
the target and observed revisions before acting. The agent SHALL be able to navigate the outline by node path and
discover applicable actions before proposing a plan.

#### Scenario: Create here after moving the cursor

- **WHEN** the reader submits “create reset here” on `rust/shift_log.rs#mod log/impl Entry` and then moves to another
  node
- **THEN** the plan identifies the original implementation block as the target and the reader can inspect its node path
  before accepting

#### Scenario: Use a compatible Codex CLI release

- **WHEN** the installed Codex app-server supports the required requests and confirms the session restrictions
- **THEN** Ardent accepts it regardless of its reported release number
- **WHEN** the server fails to confirm a required tool setting
- **THEN** Ardent identifies that setting and stops before sending the project prompt

#### Scenario: Sign in from the outline

- **WHEN** the reader starts the agent without a signed-in Codex session
- **THEN** Ardent offers Sign in with ChatGPT and allows the reader to continue the request after successful sign-in
- **AND** cancellation returns the reader to the project without editing source

### Requirement: Approve each plan before execution

For each proposed edit the agent SHALL first show a numbered outline of validated steps in execution order in a modal.
Chat text, including a message saying “yes”, SHALL grant no approval. Planning permits read-only discovery. Each step
SHALL have a concise summary and unfold to show its action, arguments, full target, reason and references to earlier
results. This includes plans to create a project tag. Each reason SHALL explain the request or a concrete choice, such
as the parameter type or how the return type represents overflow. Folded deletion steps SHALL identify the subtree
scope. Readers SHALL be able to select, unfold, fold and page through steps using the configured navigation keys. The
selected row SHALL use the outline’s cursor and highlight at every nesting depth. For a creation with initialization
fields, the child type SHALL appear as a foldable `argument` row containing those fields. Folding the row SHALL keep the
target and action visible. All steps and creation arguments SHALL start folded. An expanded step SHALL mark `target`,
`action`, `using` and `reason` rows with the outline property circle and show them before its arguments. The `using` row
SHALL list referenced prior results in execution order, including chained references, as `using: step 1, step 2`.
Function bodies and multiline arguments SHALL occupy a selectable row with a line count. The view-text command (default
`v`) SHALL open the full value in the read-only multiline viewer. Esc SHALL return to the selected row. A multiline
reason SHALL show its line count. The view-text command SHALL open any reason. Scalar fields SHALL use the outline
property marker and identify any child that owns the field. Review SHALL omit internal creation scope tokens. The code
preview SHALL omit boundary blank lines and common indentation, preserve internal line breaks and relative indentation,
and leave the approved value intact. The bottom of the modal SHALL ask whether to accept the plan, with Yes and No
choices. Only the reader's explicit Yes SHALL authorize the exact steps, in order, at most once. Configured navigation
and view-text keys SHALL retain their actions during review. If a binding uses an approval key, the footer SHALL
identify a separate approval key. Any change to the plan SHALL require fresh approval.

#### Scenario: Review two steps

- **WHEN** the reader asks to create `reset` with return type `u32` in the selected impl
- **THEN** the modal lists “Create function reset” followed by “Set return type to u32 on reset”
- **AND** unfolding the first step identifies the selected impl and unfolding the second identifies the result of step
  one
- **AND** the source remains identical while the question is open and after No, `q` or Esc

#### Scenario: Select plan details

- **WHEN** the reader moves down or up through an expanded step
- **THEN** the cursor visits each visible detail and argument in display order, including scalar initialization fields
- **AND** folding from a leaf selects its parent

#### Scenario: Inspect a replacement body

- **WHEN** a plan proposes replacing a long function body
- **THEN** the reader can unfold the step, select its `argument` row, press `v` and page through the proposed code
- **AND** opening, scrolling and closing the text viewer leaves the source untouched

#### Scenario: Refuse an unapproved write

- **WHEN** an agent requests a write before approval, substitutes `u64` after approval of `u32`, or repeats an already
  executed step
- **THEN** Ardent refuses that request and preserves the current source
- **AND** a revised plan can run only after the reader sees and accepts it

#### Scenario: Close an agent request

- **WHEN** the reader presses the default outline key `G`
- **THEN** Ardent opens Ask agent or restores the pending request
- **AND** in the modal input `q` and `:` enter text and Esc closes the window while retaining the transcript
- **AND** pressing `q` during planning cancels the request, and pressing it during review dismisses the unapproved plan

#### Scenario: Return to the outline during an approved edit

- **WHEN** the reader presses `q` while the agent executes an approved plan
- **THEN** the outline regains focus and the approved work continues
- **AND** the reader can return with `G`, read the outcome and dismiss it with `q`
- **AND** reopening the modal after dismissal puts the reader in the follow-up input

## ADDED Requirements

### Requirement: Answer questions in one project conversation

The agent SHALL answer in plain text, ask for clarification or propose an edit as the request requires. Ardent SHALL
keep one chronological transcript in memory until the project browser closes. It SHALL retain each turn's target, label
target changes and supply prior turns for follow-ups. Clarifications SHALL retain the pending request's target and
observed revisions.

#### Scenario: Answer a question and continue the exchange

- **WHEN** the reader asks “What does this function return?” and the agent supplies an explanation
- **THEN** the explanation appears as an Agent turn without an approval prompt or a project write
- **WHEN** the reader asks “Why?” in the modal
- **THEN** the agent receives the preceding question and answer and the same target

#### Scenario: Request a function implementation by behavior

- **WHEN** the reader asks the agent to implement factorial in an eligible Rust scope
- **THEN** the agent proposes a signature and body using the project's conventions and available actions
- **AND** the reader can review the parameters, return type and body before approving any write
- **AND** bare Rust body code appears on indented lines between the braces, using the target’s line endings and
  preserving multiline literal contents
- **AND** the approved body matches the reviewed bytes
- **AND** a request for a declaration alone can still produce an empty function

#### Scenario: Ask about a second node

- **GIVEN** the transcript contains a question and answer about `notes.md#list.1`
- **WHEN** the reader submits a question through `:` on `notes.md#list.2`
- **THEN** the new exchange targets the second node and the modal label reads `Ask agent: notes.md#list.2`
- **AND** the transcript marks the change with that label and retains the earlier turns with their original context
- **WHEN** the reader closes and relaunches the browser
- **THEN** the new browser session starts with an empty transcript

#### Scenario: Clarify after browsing elsewhere

- **WHEN** the agent asks which property to change, the reader browses elsewhere, then reopens with `G` and answers
- **THEN** the clarification belongs to the original request and uses its target and observed revisions
- **AND** a resulting edit plan requires explicit approval before any write

#### Scenario: Abandon a clarification

- **WHEN** the reader presses Ctrl+G in the clarification input
- **THEN** the modal closes and the reader can submit a fresh question on another node
- **AND** the transcript keeps the earlier turns and the host sends no clarification answer
