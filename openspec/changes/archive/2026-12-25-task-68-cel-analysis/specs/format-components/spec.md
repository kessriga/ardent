# Spec Delta

## MODIFIED Requirements

### Requirement: Supply rules on a format type

A format plugin SHALL be able to declare invariants and action preconditions on local types in its manifest's `tags` map
using the project rule syntax. Ardent SHALL qualify owners in the plugin namespace, validate the declarations and check
preconditions before edits and report invariant failures after edits in project and single-file browsing. A package
without rules SHALL retain its current behavior.

#### Scenario: Edit the same file through two entry points

- **GIVEN** a format plugin declares an invariant that requires a section to keep at least one child
- **WHEN** a reader removes its last child in a project or a single-file browser
- **THEN** both entry points save the edit and report the same qualified rule and section

#### Scenario: Load a malformed plugin rule

- **WHEN** a format manifest supplies a precondition with a missing message
- **THEN** Ardent identifies the package, type, action and invalid rule and refuses to use the invalid declaration

### Requirement: Optional support for source creation

A format plugin MAY declare create grants on its tags, supported child types for a parent and owners of named inputs.
The plugin SHALL receive the source snapshot, parent identity, child type and only its format inputs in signature order.
It SHALL validate those inputs and return one byte offset and the bytes to insert or a diagnostic. The host alone SHALL
write source. It SHALL preserve each binding and distinguish omitted inputs from empty strings.

#### Scenario: Omit an input before another supplied value

- **GIVEN** a format exports `creation-slots` and declares a name, an optional Boolean, an optional note and a rank
- **WHEN** a caller supplies `--name x --note= --rank 4`
- **THEN** the plugin receives `some("x")`, `none`, `some("")` and `some("4")` in order
- **AND** the host validates only the supplied values

#### Scenario: Preserve the earlier ordered interface

- **GIVEN** a format exports only the original ordered creation interface
- **WHEN** a caller omits trailing optional inputs
- **THEN** the plugin receives the supplied prefix in signature order
- **WHEN** a caller skips an input before a later supplied value
- **THEN** Ardent explains the limitation and leaves the source unchanged

#### Scenario: Forward arguments without interactive input

- **WHEN** a caller requests `create-node rust.fn --name reset` on an eligible Rust node
- **THEN** the Rust plugin receives `rust.fn` and the function's name `reset` and can prepare an insertion using only
  those inputs, the parent and the source bytes

#### Scenario: A scanner predates source actions

- **WHEN** an installed format plugin omits creation support
- **THEN** its files still scan and open normally and discovery offers no create operation for them

#### Scenario: A plugin fails while preparing an edit

- **WHEN** the plugin rejects the supplied values, traps or returns an invalid offset
- **THEN** the caller receives a failure and the original source stays intact
