# Hosted agent delta

## ADDED Requirements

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
