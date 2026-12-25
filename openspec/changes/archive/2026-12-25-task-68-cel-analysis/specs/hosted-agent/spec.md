# Spec Delta

## MODIFIED Requirements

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
