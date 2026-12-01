# Format components

## ADDED Requirements

### Requirement: Optional support for source creation

A format plugin MAY declare create permissions on its own tags. It MAY advertise the child types it can insert under a
source parent and describe each type's ordered arguments. For an eligible request the plugin SHALL receive the source
snapshot, parent identity, child type and supplied trailing arguments. It SHALL validate the arguments and return one
byte offset and the bytes to insert, or a diagnostic. The host SHALL retain exclusive control of the source write.

#### Scenario: Forward arguments without interactive input

- **WHEN** a caller requests `create rust.fn reset` on an eligible Rust node
- **THEN** the Rust plugin receives `rust.fn` and the single argument `reset` and can prepare an insertion using only
  those inputs, the parent and the source bytes

#### Scenario: A scanner predates source actions

- **WHEN** an installed format plugin omits creation support
- **THEN** its files still scan and open normally and discovery offers no create operation for them

#### Scenario: A plugin fails while preparing an edit

- **WHEN** the plugin rejects the argument list, traps or returns an invalid offset
- **THEN** the caller receives a failure and the original source stays intact
