# Computed node properties

## ADDED Requirements

### Requirement: Read ordered direct children in CEL

Ardent SHALL expose `children` to a formula as a list of the selected node's direct children in source order with
zero-based CEL indexing. Child facts SHALL include intrinsic name and source properties, including scalar content where
supplied. Changes to child order, membership or content SHALL take effect on refresh. Existing `node` and `descendants`
inputs SHALL retain their meanings.

#### Scenario: Follow a position through a deletion

- **WHEN** a node has children A, B and C and a formula reads `children[1]`'s name
- **THEN** the displayed result is B
- **WHEN** A is deleted
- **THEN** the same expression gives C
- **WHEN** B is also deleted
- **THEN** the inspector reports an out-of-range evaluation and independent formulas still display their values

#### Scenario: Exclude grandchildren from a keyed lookup

- **WHEN** an item contains only `metadata: {name: api}` and its rule reads the direct child named `name`
- **THEN** the result identifies a missing child
- **WHEN** a sibling of `metadata` named `name` is added with value `worker`
- **THEN** the rule returns `worker`

### Requirement: Evaluate tag formulas on the receiving node

A node SHALL evaluate a formula inherited through its type or assigned tags against its own resolved inputs, including
the inherited or overridden summary key. Unrelated nodes SHALL retain their existing presentation. Formula, template and
dependency errors SHALL identify the failed property and preserve independent results within the existing evaluation
limits.

#### Scenario: Use one declaration on two nodes

- **WHEN** two tagged items inherit the same formula and select different scalar children through their effective
  `key-name` values
- **THEN** each item shows its own child's content, including after reopening the file
- **AND** removing the tag from one item removes that contribution only from that item
