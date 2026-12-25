# hosted-agent Specification

## Purpose

Let a reader direct a project-bound agent from the outline and approve the exact actions it may execute.

## Requirements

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

### Requirement: Read complete source files across the open project

During planning the agent SHALL be able to discover and read complete project source files by project-relative path.
Reads SHALL work across directories, independently of the selection, format plugin coverage and scan status. Reading
source SHALL require neither a shell nor approval of an edit plan. Each write still requires a granted action on an
outline target and the reader's approval.

#### Scenario: Follow a caller outside the outline

- **WHEN** a reader selects a Rust function and its caller is in a Python script with no installed Python format plugin
- **THEN** the agent can find the script and read its complete current source before proposing an edit to the function
- **AND** reading the script grants no permission to edit it

### Requirement: Approve each plan before execution

Planning SHALL permit read-only discovery. Before writing, the agent SHALL show a numbered outline of validated steps in
execution order. Only an explicit Yes to the modal’s whole-plan question SHALL authorize those exact steps, in order,
once. No dismisses the plan. Chat text grants no approval. Changing the plan SHALL require fresh approval.

#### Scenario: Inspect a folded plan

- **WHEN** the agent proposes edits, including a project tag
- **THEN** each step starts folded and shows a concise summary
- **AND** a deletion identifies the subtree it removes
- **AND** the reader can select, unfold, fold and page with the configured keys
- **AND** the selected row has the outline cursor and highlight at every depth, including when a page starts on a
  continuation line

#### Scenario: Identify what each step changes and why

- **WHEN** the reader unfolds a step
- **THEN** its full target, action and reason appear above the arguments with lowercase labels and the outline property
  circle
- **AND** a step that depends on earlier results shows the chain in execution order, for example
  `⚬ using: step 1, step 2`
- **AND** the reason identifies the request or explains a concrete choice such as a parameter type or overflow behavior
- **AND** the reader can open any reason with the view-text key (default `v`)
- **AND** a multiline reason shows its line count

#### Scenario: Inspect creation arguments

- **WHEN** a creation step has initialization fields
- **THEN** its child type appears in a folded `argument` row that unfolds to show the fields
- **AND** scalar fields use the outline property circle and identify their owning child, with internal creation scope
  tokens omitted
- **AND** folding the argument leaves the target and action visible

#### Scenario: Inspect a multiline value

- **WHEN** a step contains a function body or multiline argument
- **THEN** its selectable argument row shows the line count and the view-text key opens its full value in the read-only
  viewer
- **AND** the code preview removes boundary blank lines and common indentation, preserving internal line breaks,
  relative indentation and the approved bytes
- **AND** Esc returns to the selected row

#### Scenario: Review with a personal keymap

- **WHEN** a navigation or view-text binding uses an approval key
- **THEN** it retains its configured action and the footer identifies a separate approval key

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

### Requirement: Confine agent access to the project tools

Ardent SHALL mediate project reads and every agent write. Agent sessions SHALL work with command execution disabled. The
hosted agent SHALL have no independent tool to change source, tags, configuration, plugins or Git metadata. This
restriction SHALL cover alternate paths, inherited handles and subprocesses. Ardent SHALL fail closed if the runtime
cannot enforce the tool restrictions.

#### Scenario: Complete a plan with local commands disabled

- **WHEN** a signed-in reader approves a granted create action in a session with no local command tool
- **THEN** the agent can read the target and Ardent executes the approved action through the project host

#### Scenario: Runtime exposes another write channel

- **WHEN** an installed runtime or inherited configuration would give the agent access to an independent writer or
  unrestricted command execution
- **THEN** Ardent disables that capability or declines to start the agent and keeps ordinary outline use available

### Requirement: Plan and execute a source node edit

The agent SHALL discover and propose the same node edit and property actions as a reader. Review SHALL identify the
action, target and replacement text, preserving the existing approval and stale-revision checks.

#### Scenario: Change a parameter and fill a body

- **WHEN** an agent proposes a change to a parameter declaration or function body
- **THEN** review shows the concrete target and requested change before writing
- **AND** a stale target or an action the plugin no longer offers cannot publish a replacement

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

### Requirement: Discover and submit a specific action choice

Discovery SHALL expose typed selector references in `allowed-values`. Each offer SHALL show the node path, granting tags
and availability at the reviewed revision. The agent SHALL preview declared arguments, supply outstanding values by
owner and declaration and present a complete candidate for approval. Preview and plan review SHALL resolve the same
bindings, including on earlier steps’ results. Execution SHALL require an enabled offer after approval.

#### Scenario: Review stored values on a newly created node

- **WHEN** the agent proposes creation with stored values
- **THEN** `arguments` contains only the child type and each value in `initialization` identifies its owner and
  declaration
- **AND** plan review shows each stored assignment’s full node path, qualified property name and prepared value for that
  step

#### Scenario: Create a function and set its return type

- **WHEN** the agent previews creation on an eligible impl with the `rust.fn` tag as its `child-type` argument
- **THEN** preview requests the function's `system.root.name` with its identifier constraint
- **WHEN** the reader approves a plan supplying `reset` for that property and `set-property` with
  `["return-type", "u32"]` on the first step's result
- **THEN** the host applies those exact requests in order and sync shows the new function's return type

#### Scenario: Only one of two choices is enabled

- **WHEN** the agent inspects a function with a local restriction on visibility
- **THEN** it can distinguish the disabled visibility choice from an enabled return type choice in the structured list
- **AND** the host refuses a request to set visibility, including one submitted without discovery or disabled after
  review

#### Scenario: Discover subtree deletion

- **WHEN** the agent discovers `delete-node` on an eligible node
- **THEN** its description states that deletion removes the selected node and all its descendants from the source file
- **AND** the action has an empty parameter list and no separate `scope` field

### Requirement: Review later edits against a preview of the created child

When a plan refers to the result of a create step, the host SHALL preview creation in memory at the reviewed revision
and discover actions on the resulting child. Review SHALL bind later steps to the concrete choices on that preview, in
plan order. Preview SHALL leave source, structure, views and project configuration untouched. After approval each step
SHALL use the actual preceding result and recheck the grant, support, arguments, initialization values and revision.

#### Scenario: Preview a named field and its next edit

- **WHEN** a plan creates `rust.field count u32` on a braced struct and sets `declared-type` to `u64` on step one's
  result
- **THEN** the reader can review both operations with their targets and values before either reaches disk
- **AND** dismissing the plan leaves the project intact
- **WHEN** the reader approves the plan on the same revision
- **THEN** execution creates the field, uses its returned path and revision for the second edit, and sync shows
  `count: u64`

#### Scenario: Reject a follow-up absent from the preview

- **WHEN** a plan creates an unnamed tuple field then requests `set-property name` on that result
- **THEN** review identifies the unavailable edit before approval and leaves the tuple struct intact

#### Scenario: Apply permissions to a previewed checkbox

- **WHEN** a plan creates a checkbox and then sets its `checked` property through the preceding result
- **THEN** review exposes the same qualified property and constraints as the picker on the equivalent child
- **AND** a restriction or external edit introduced before execution prevents the affected step and later steps. The
  reader sees which earlier steps committed

#### Scenario: A preceding step refreshes a tag anchor

- **WHEN** the first approved source edit refreshes a tag anchor and the next step adds an authored value in that file
- **THEN** the host accepts the tag revision produced by its first step and applies the second step
- **AND** an intervening edit by another writer rejects the remaining step and preserves that edit

### Requirement: Review and execute the exact sibling placement

A hosted agent SHALL discover and preview the same sibling placements available to the outline. Its plan SHALL show the
source node path, whole-subtree scope, direction and sibling node path. Execution SHALL require explicit approval of
that exact placement at the reviewed revision and return the moved node's resulting path and revision.

#### Scenario: Approve the placement once

- **WHEN** a reader approves moving Usage before Install
- **THEN** the host executes the move once and a later step targeting its result acts on Usage
- **AND** changing the direction or sibling requires fresh approval

#### Scenario: A path now names another sibling

- **WHEN** an earlier approved move changes which checklist item occupies a path named by a later step, either as its
  target or its destination
- **THEN** the later step acts only on the originally reviewed node or stops and reports why it cannot execute
- **AND** an external edit since review prevents execution against stale source

#### Scenario: Another reader swaps byte-identical tasks

- **WHEN** another reader swaps two byte-identical checklist items with distinct saved deadlines after a plan was
  reviewed
- **THEN** the host rejects the stale approval even though the source bytes still match

### Requirement: Propose creation of a project tag

The hosted agent SHALL be able to discover the available tag types and propose creation of a project tag through the
host. Preview SHALL use the same name checks, base selection and explicit property validation as the reader's creation
draft. The review SHALL identify the project tag, chosen type and supplied values. Only approval of that exact step
SHALL authorize the host to save it in the open project.

#### Scenario: Approve creation without a node assignment

- **GIVEN** `#issue` declares required `severity`
- **WHEN** an agent previews creation of `#bug` with type `#issue`
- **THEN** the host offers the tag for review without requesting severity
- **WHEN** the reader approves
- **THEN** the new tag appears in the `project` group after reopening, ready for assignment, and the originating node
  keeps its current tags

#### Scenario: Supply an optional project field

- **WHEN** the caller supplies an optional integer field inherited by the proposed tag
- **THEN** the host validates and saves that value on approval
- **AND** it rejects a field declared only on an unrelated tag

#### Scenario: A reviewed tag field now points to another node

- **GIVEN** a proposed project tag has a reference to the second of two sections with the same name
- **WHEN** the sections swap places between review and execution
- **THEN** the host rejects the approval and leaves the project configuration unchanged
- **AND** the reader can review the new target and approve a fresh proposal
- **WHEN** a file the agent read changes during planning, before the host prepares the proposal
- **THEN** the host rejects execution and identifies the changed file

#### Scenario: A linked file changes while Ardent prepares a tag

- **GIVEN** the host resolved a reference in the approved tag and prepared the new configuration
- **WHEN** another editor changes the linked file before the host records the write
- **THEN** the host rejects the edit and preserves the original configuration and tag assignments

#### Scenario: Reject a stale or cancelled creation

- **WHEN** the reader dismisses a proposal to create a tag with default type `#system.tag`
- **THEN** no tag is created
- **WHEN** another reader takes the proposed name or changes the type's requirements after preview and before execution
- **THEN** execution rejects the stale step, reports why, and preserves the other reader's change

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

### Requirement: Review every replacement in a projected plan

Before approval the host SHALL show every prepared replacement in execution order, grouped within each step by
project-relative file and enclosing node when available. It SHALL show the old and new text and identify line locations
when a file has no outline or no enclosing node. Preview and dismissal SHALL leave the project untouched.

#### Scenario: Inspect two callers on the same line

- **WHEN** a rename changes a declaration in one outline and two calls on the same line of another file without an
  outline
- **THEN** the reader can inspect the declaration under its node path and each call at its own position on that line,
  with the old and new text
- **AND** dismissing the review preserves both files

### Requirement: Prepare dependent actions on the projected workspace

Each step SHALL see all earlier prepared changes and their actual resulting node paths and revisions. The host SHALL
offer the whole plan for approval only when every step can prepare against that projected state. Execution SHALL stop if
a preceding result differs from the one reviewed or an external change invalidates a later step.

#### Scenario: A prior step introduces a caller

- **WHEN** a set step adds a call to `Engine::reset` and the next step renames that method to `restart`
- **THEN** the rename preview includes the new call at its projected location while disk still holds the original source
- **AND** approval applies the set and rename in order, and the resulting call names `restart`

#### Scenario: Address a renamed declaration

- **WHEN** a plan renames a method and then sets a property on the first step's result
- **THEN** the property preview identifies the renamed method by its resulting node path
- **AND** execution uses that same result after the rename succeeds

#### Scenario: A create step references a renamed node in another file

- **WHEN** a later create step requires a reference to a node renamed by an earlier step
- **THEN** its allowed reference values include the projected node path and exclude the obsolete path
- **AND** a child declared by a tag on that node can be referenced under its renamed parent

#### Scenario: A provider can only see the on-disk files

- **WHEN** a dependent action cannot prepare using earlier projected changes
- **THEN** review identifies the step it cannot prepare and leaves the plan unapproved and source intact

#### Scenario: Stop after an external edit between steps

- **WHEN** step one commits and an external edit invalidates step two's prepared rename
- **THEN** the outcome identifies the completed step, the rejected rename and any skipped steps
- **AND** Ardent preserves the first step and the external edit and requires fresh review to continue

#### Scenario: A later structural grant is revoked before approval

- **WHEN** a later create or property edit loses its grant between review and approval
- **THEN** Ardent rejects the plan before publishing the first step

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

### Requirement: Review an agent move against the projected project

A hosted agent SHALL discover the same eligible parents as the outline and submit the selected subtree, action ID,
revision and destination node path. Review SHALL show the same repairs, warnings and visibility reasons for the same
inputs. Approval SHALL bind the exact destination and all affected edits. Later steps SHALL use the moved node’s
projected path and revision.

#### Scenario: An earlier step creates another use

- **WHEN** a preceding step adds a caller of the declaration being moved
- **THEN** the move preview includes that caller at its projected location before the plan writes anything
- **AND** if the provider cannot verify that projection, Ardent reports the blocked step before approval

#### Scenario: Use the result of a move

- **WHEN** a reader approves a plan that moves a node to another file and edits a property of the result
- **THEN** the later step edits the moved node even if another node now occupies its old path
- **AND** the host stops if the actual result differs from the reviewed path or revision

#### Scenario: Substitute a different destination

- **WHEN** the submitted destination differs from the parent in the approved plan
- **THEN** Ardent rejects the substitution and requires a new review before writing

### Requirement: Apply rules to each step of a hosted plan

The host SHALL check permissions and preconditions on the current state at each step. Semantic diagnostics SHALL leave
the step successful.

#### Scenario: An invalid step precedes its intended repair

- **WHEN** a plan first lowers the frequency of an active task to its count and then proposes to reset the count
- **THEN** the host can apply both authorized steps and the repair clears the invariant failure

#### Scenario: A preceding edit changes availability

- **WHEN** the first step changes a property needed by the second step's precondition
- **THEN** preview of the second step sees the proposed value and explains any resulting failure
- **AND** preview leaves source, configuration and views unchanged

#### Scenario: A rename or move changes a reference

- **WHEN** an earlier step rewrites a reference in the project configuration or a separate file's view
- **THEN** later steps check the proposed reference and source text together
- **AND** if a precondition fails during review, the original files, configuration and views remain unchanged

#### Scenario: An approved plan becomes stale

- **WHEN** a precondition blocks an approved step during the checks before the first write
- **THEN** the agent receives the step number, target and reason and no step commits
- **WHEN** an external change instead blocks the next step after an earlier action committed
- **THEN** the host reports the completed action, rejects the affected step and skips later steps

#### Scenario: A preview resolves a link without a separate file read

- **GIVEN** the agent completes a node or project tag preview with a link to `b.md#Existing.2`
- **AND** the agent has never requested the source or outline of `b.md`
- **WHEN** an external edit swaps the two sections before the agent submits the same proposal
- **THEN** the host identifies `b.md` and rejects the stale proposal before asking the reader to approve it
- **AND** a change to an unrelated file alone leaves the proposal valid
