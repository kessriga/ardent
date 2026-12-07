# Approve a sibling move

## ADDED Requirements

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
