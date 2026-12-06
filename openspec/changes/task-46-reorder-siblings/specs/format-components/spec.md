# Format support for sibling placement

## ADDED Requirements

### Requirement: Describe legal sibling placements and their source extents

A format plugin MAY offer sibling placement. For each supported placement it SHALL identify the complete source subtree,
the destination boundary and any required separator changes. The host SHALL accept only a bounded edit that preserves
unrelated bytes and rescans to exactly the requested sibling order with the same nodes, parents and descendants.

#### Scenario: An installed scanner has no move support

- **WHEN** a caller browses nodes produced by a format plugin without sibling placement support
- **THEN** scanning still works, discovery offers no enabled move, and a direct request leaves source intact

#### Scenario: A candidate produces the right order by rewriting another item

- **WHEN** a plugin proposes a move that also rewrites a neighboring item's contents, supplies an out-of-range extent,
  or makes an existing descendant change parents
- **THEN** Ardent rejects the candidate before publishing any source or view edits

#### Scenario: Discovery in a long list of interchangeable siblings

- **WHEN** a format plugin certifies that every placement within a group of siblings preserves the outline
- **THEN** discovery lists the eligible positions from that single result, and executing a move still verifies the
  chosen permutation against the current source
