## MODIFIED Requirements

### Requirement: Start a session in the open project

A reader with an eligible ChatGPT account SHALL be able to start Codex from the outline without an API key. Submission
SHALL capture the outline context, node path, observed source revision and, for a selected property, its qualified name
on that node. Modal follow-ups SHALL retain that target. The host SHALL validate the target and revisions before acting.
The agent SHALL be able to navigate by node path and discover applicable actions before proposing a plan.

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

#### Scenario: Ask about a read-only property

- **WHEN** the reader submits “Why is this overdue?” on a read-only `⁘issue.due` property
- **THEN** the agent receives the question, the owning node path and the qualified property name
- **AND** the property stays read-only and the question authorizes no edit

### Requirement: Answer questions in one project conversation

The agent SHALL answer in plain text, ask for clarification or propose an edit as the request requires. Ardent SHALL
keep one chronological transcript in memory until the project browser closes. It SHALL keep the node and any qualified
property with each turn, label changes to either and supply prior turns with their targets for follow-ups.
Clarifications SHALL retain the pending request's target and observed revisions.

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

#### Scenario: Follow up about one property after selecting another

- **GIVEN** the reader asked about `⁘issue.due` and then selected `⁘review.due` on the same node
- **WHEN** the reader resumes Ask agent and submits a follow-up or answers a clarification
- **THEN** the agent receives the original node and `⁘issue.due` as the target
- **WHEN** the exchange ends and the reader submits a fresh question from the bar on `⁘review.due`
- **THEN** the transcript marks the property change and the new request preserves each earlier turn’s original target
- **WHEN** the reader later submits a question from the owning node
- **THEN** the new request identifies the node alone and retains both property selections in its history
