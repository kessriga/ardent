# Source actions

## ADDED Requirements

### Requirement: Describe complete action signatures

For each granted action supported by the active format plugin, read-only discovery SHALL give the outline and agent the
same verb and ordered parameters, including each name, type, required status and applicable value constraints. Discovery
SHALL bind the target to a source revision. Creating a Rust function SHALL keep the existing child-type-first
invocation.

#### Scenario: Inspect a create signature

- **WHEN** either caller asks what it can do at the same eligible impl and revision
- **THEN** it can identify the verb `create`, required child type `rust.fn`, and required text argument `name` with the
  Rust identifier and local name constraints
- **AND** inspecting the signature leaves source and authored project data unchanged

### Requirement: Set a granted source property

Ardent SHALL accept `set <property> <value>` for one source-backed property on one node path. For each submission it
SHALL resolve the target, recheck current ownership, source revision, grants, plugin support and arguments, and restrict
the edit to that property's source. Success SHALL preserve surrounding bytes, sync and return the affected node path.
Source actions SHALL support incremental edits without requiring a build or type check.

#### Scenario: Direct submission without a grant

- **WHEN** a caller directly submits a set action for a different property on a node that grants only visibility
- **THEN** Ardent rejects the request and all source bytes remain identical

#### Scenario: Selection changed since discovery

- **WHEN** the file revision, grant or format ownership changes after discovery
- **THEN** execution against the old selection rejects the edit and preserves the current source

#### Scenario: Set an absent return type

- **WHEN** a caller submits the permitted return type on an empty return child
- **THEN** sync reports the written value at the same node path and preserves the function body and surrounding source
