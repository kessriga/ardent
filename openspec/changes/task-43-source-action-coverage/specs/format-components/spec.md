# Prospective node metadata

## MODIFIED Requirements

### Requirement: Optional support for source creation

A format plugin MAY declare create permissions on its own tags. It MAY advertise the child types it can insert under a
source parent and describe their prospective structure. To prepare an insertion the plugin SHALL receive the source
snapshot, parent identity, child type and resolved initialization values. It SHALL validate those values and return one
byte offset and the bytes to insert, or a diagnostic. The host SHALL retain exclusive control of the source write.

#### Scenario: Forward arguments without interactive input

- **WHEN** a caller requests `create-node rust.fn reset` on an eligible Rust node
- **THEN** the Rust plugin receives `rust.fn` and the function's name `reset` and can prepare an insertion using only
  those inputs, the parent and the source bytes

#### Scenario: A scanner predates source actions

- **WHEN** an installed format plugin omits creation support
- **THEN** its files still scan and open normally and discovery offers no create operation for them

#### Scenario: A plugin fails while preparing an edit

- **WHEN** the plugin rejects the supplied values, traps or returns an invalid offset
- **THEN** the caller receives a failure and the original source stays intact

## ADDED Requirements

### Requirement: Describe the prospective structure of a creation choice

For each supported parent, child type and revision, the format SHALL identify the proposed node and any required
descendants, their applicable declarations, source constraints and values it can supply. The host SHALL resolve missing
values against qualified properties on their draft owners. It SHALL reject ambiguous or malformed descriptions before
offering an executable creation.

#### Scenario: Create the same field tag in two source forms

- **WHEN** the selected child type is `rust.field` on a braced struct or a tuple struct
- **THEN** both prospective fields require a declared type, and only the braced field needs a written name
- **AND** the component preparing the insertion receives the values resolved for the selected source form

#### Scenario: Load a component with the earlier creation interface

- **WHEN** a component uses the earlier ordered creation interface for an offer with known property bindings
- **THEN** the host preserves its supported inputs, order and constraints through an adapter and exposes the properties
  to both callers through preview
- **AND** an ambiguous or unmapped input makes that offer unavailable with a reason
