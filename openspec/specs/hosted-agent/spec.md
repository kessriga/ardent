# hosted-agent Specification

## Purpose

Let a reader direct a project-bound agent from the outline and approve the exact actions it may execute.

## Requirements

### Requirement: Start a session in the open project

Ardent SHALL allow a reader to start a Codex session from the outline using an eligible ChatGPT account without an API
key. Each request SHALL include the selected outline context, node path and observed source revision at submission. The
agent SHALL be able to navigate the outline by node path and discover applicable actions before proposing a plan.

#### Scenario: Create here after moving the cursor

- **WHEN** the reader submits “create reset here” on `rust/shift_log.rs#mod log/impl Entry` and then moves to another
  node
- **THEN** the plan identifies the original implementation block as the target and the reader can inspect its node path
  before accepting

#### Scenario: Sign in from the outline

- **WHEN** the reader starts the agent without a signed-in Codex session
- **THEN** Ardent offers Sign in with ChatGPT and allows the reader to continue the request after successful sign-in
- **AND** cancellation returns the reader to the project without editing source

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

Discovery SHALL expose typed references in the selector's `allowed-values`. Each offer SHALL identify the target node
path, granting tags and availability at the reviewed revision. The agent SHALL use action preview with the declared
arguments to discover outstanding properties, supply them by owner and declaration, and present a complete candidate for
approval. Selector-first plan shorthand SHALL resolve to the same bindings. Execution SHALL require an enabled offer
after approval.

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
host. Preview SHALL use the same name checks, type default, eligible types and required properties as the reader's
creation draft. The review SHALL identify the project tag, chosen type and supplied values. Only approval of that exact
step SHALL authorize the host to save it in the open project.

#### Scenario: Approve creation without a node assignment

- **GIVEN** `#issue` declares required `severity`
- **WHEN** an agent previews creation of `#bug` with type `#issue`
- **THEN** the host requests the missing severity and the reader can review the completed values before any write
- **WHEN** the reader approves
- **THEN** the new tag appears in the Project group after reopening, ready for assignment, and the originating node
  keeps its current tags

#### Scenario: Reject a stale or cancelled creation

- **WHEN** the reader dismisses a proposal to create a tag with default type `#system.tag`
- **THEN** no tag is created
- **WHEN** another reader takes the proposed name or changes the type's requirements after preview and before execution
- **THEN** execution rejects the stale step, reports why, and preserves the other reader's change
