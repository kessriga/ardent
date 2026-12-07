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

## MODIFIED Requirements

### Requirement: Type tags for every scanned format

The host SHALL accept type declarations and source values from the same scan revision. A plugin MAY refine a node’s type
independently of its kind. The host SHALL qualify each plugin tag with its tag namespace. For scanners without
declarations it SHALL use `<namespace>.<kind>`. The file root SHALL use `<namespace>.file`. Type alone SHALL add no
inline row.

#### Scenario: Read a mixin alongside a structural type

- **WHEN** a component declares `vis-item` with `[#tag]` and `fn` with `[#node, vis-item]`
- **THEN** the host resolves their types as `#tag` and `#node` and lists only `vis-item` as an additional tag on `fn`
- **AND** the host uses `#node` for the file type and for declarations that omit a marker

#### Scenario: A format uses a separate tag namespace

- **WHEN** a format plugin named `company-parser` uses the namespace `demo` and declares a structural type `section` and
  a mixin `captioned`
- **THEN** the browser identifies the file as `demo.file`, the section as `demo.section` and the mixin as
  `demo.captioned`
- **AND** the project still enables the format plugin by its package name `company-parser`

#### Scenario: An existing scanner supplies only kinds

- **WHEN** a scanner named `demo` reports a child with kind `section`
- **THEN** the browser can inspect types `demo.file` and `demo.section`, navigate the original paths and preview the
  source

#### Scenario: A format refines a structural kind

- **WHEN** a format plugin identifies a checkbox among ordinary list items
- **THEN** the properties identify the checkbox type while its structural kind and sibling numbering remain those of an
  item

### Requirement: Describe the prospective structure of a creation choice

For each supported parent, child type and revision, the format SHALL identify the proposed node and any required
descendants, their applicable declarations, source constraints and values it can supply. The host SHALL resolve missing
values against qualified properties on their draft owners. It SHALL reject ambiguous or malformed descriptions before
offering an executable creation. A creation signature MAY bind a String input to the inherited `node.content` property.

#### Scenario: Resolve a source content input

- **WHEN** a bundled format offers an input for written text previously exposed as a local `text` property
- **THEN** the input is named `content` and binds to `node.content` on its draft owner
- **AND** an earlier component with a declared format-local `text` binding keeps its own input name and declaration

#### Scenario: Create the same field tag in two source forms

- **WHEN** the selected child type is `rust.field` on a braced struct or a tuple struct
- **THEN** both prospective fields require a declared type, and only the braced field needs a written name
- **AND** the component preparing the insertion receives the values resolved for the selected source form

#### Scenario: Load a component with the earlier creation interface

- **WHEN** a component uses the earlier ordered creation interface for an offer with known property bindings
- **THEN** the host preserves its supported inputs, order and constraints through an adapter and exposes the properties
  to both callers through preview
- **AND** an ambiguous or unmapped input makes that offer unavailable with a reason
