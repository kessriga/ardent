# Preview a dependent source action

## MODIFIED Requirements

### Requirement: Discover and submit a specific action choice

Hosted discovery SHALL expose typed references in the selector argument's `allowed-values`. Each offer SHALL identify
the target node path, granting tags and availability at the reviewed revision. The agent SHALL use action preview with
the declared arguments to discover outstanding properties, supply them by owner and declaration, and present a complete
candidate for approval. Selector-first plan shorthand SHALL resolve to the same bindings. Execution SHALL require an
enabled offer after approval.

#### Scenario: Create a function and set its return type

- **WHEN** the agent previews creation on an eligible impl with the `rust.fn` tag as its `child-type` argument
- **THEN** preview requests the function's `root.name` with its identifier constraint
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

## ADDED Requirements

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
