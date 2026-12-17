# Spec Delta

## MODIFIED Requirements

### Requirement: Move one Rust declaration within its crate

The Rust package SHALL offer `>rust.move` backed by `@rust.move` for eligible module-level free functions, structs,
enums, constants, statics and type aliases. These items SHALL move to eligible inline modules, file-backed modules or
the crate root in the same crate. Inherent methods and associated functions SHALL move only between compatible inherent
`impl` blocks. For these moves, only the declaration and its descendants SHALL relocate. Implementations and
dependencies SHALL stay in place.

#### Scenario: Move a documented declaration

- **WHEN** a caller moves an attributed free function from an inline module into a tracked module file
- **THEN** its documentation, attributes, signature and body move together and it appears at the destination node path
- **AND** moving a struct or enum preserves its fields or variants, leaving inherent and trait `impl` blocks at their
  original locations

#### Scenario: Reject unsupported selections

- **WHEN** a caller selects a member of a trait implementation, an inherent associated constant or type, a module or a
  nested function, or chooses a destination in another crate
- **THEN** discovery offers no such relocation and a direct request preserves the workspace
- **AND** disabling the server cannot expose an unchecked structural alternative for the same move

## ADDED Requirements

### Requirement: Choose an existing trait for a member

Rust Move SHALL accept a method, associated type or associated constant declared directly on a trait. The outline and
hosted agent SHALL offer the same eligible destination traits by node path in the same crate and identify every affected
implementation. Direct requests SHALL enforce the same checks. Move SHALL preserve all other trait requirements, generic
bounds and supertrait relationships. It SHALL keep all traits and implementation blocks in place.

#### Scenario: Choose a trait by its resolved identity

- **GIVEN** two modules declare a trait named `Control` and only one has compatible implementations
- **WHEN** either caller selects `trait Engine/fn reset`
- **THEN** both offer the compatible `Control` by node path and show the affected implementations for that choice
- **AND** neither offers the source trait, a module or an implementation block as the destination

#### Scenario: Avoid changing a generic caller’s contract

- **WHEN** moving `reset` to `Control` would require changing a caller’s bound from `T: Engine` to `T: Engine + Control`
- **THEN** Ardent identifies the caller and refuses the move without adding a bound or making `Control` a supertrait

### Requirement: Match implementations and preserve defaults

Every source implementation SHALL have a unique compatible destination implementation for the same resolved type,
arguments and constraints. Move SHALL transfer each explicit definition with the declaration and preserve inherited
defaults without inserting overrides. Extra destination implementations SHALL be eligible only when the member supplies
a default they can inherit. Ardent SHALL reject incomplete evidence for the pairing, ambiguous matches and conflicting
members.

#### Scenario: Transfer a required method

- **GIVEN** `Motor` and `Pump` each implement both `Engine` and `Control`
- **WHEN** a reader moves the required method `Engine::reset` to `Control`
- **THEN** each definition moves to the corresponding `Control` implementation with its body, documentation and
  attributes
- **AND** each source block remains, even if empty

#### Scenario: Extend a default to more types

- **GIVEN** `Circle: Shape` declares a default `is_empty` that uses only `Shape::area`
- **AND** one circle type overrides it, another inherits it and `Rectangle` implements only `Shape`
- **WHEN** the default moves to `Shape`
- **THEN** review distinguishes the override, the inherited default and the new default for `Rectangle`
- **AND** only the explicit override moves between implementation blocks

#### Scenario: Refuse a missing destination implementation

- **WHEN** `Motor` implements `Engine` but lacks a matching `Control` implementation, even if it inherits `reset`
- **THEN** discovery omits `Control` and a direct request identifies the missing match without creating an
  implementation

#### Scenario: Refuse an extra implementation for a required member

- **WHEN** `Control` has an additional implementation that would lack the required `type Output`
- **THEN** Ardent excludes the destination and rejects a direct request without inventing a definition

#### Scenario: Reject a conflicting or uncertain match

- **WHEN** the destination already declares the member, a generic implementation covers different types or a conditional
  implementation prevents a unique match
- **THEN** Ardent omits that destination, explains the conflict on a direct request and preserves all files

### Requirement: Preserve Rust uses when a trait member moves

Move SHALL repair imports and qualified uses. Each use SHALL keep its definition or default. Unrelated uses SHALL retain
their spelling and bindings. Move SHALL reject unresolved or ambiguous affected bindings, changes in which
implementation a call selects and new errors its rust-analyzer checks report in affected signatures, bodies, callers or
trait object uses. A successful move does not guarantee compilation.

#### Scenario: Repair associated types and constants

- **WHEN** a caller moves `Output` or `LIMIT` from `Engine` to `Control`
- **THEN** review shows the corresponding definitions and repairs such as `<Motor as Control>::Output` or
  `<Motor as Control>::LIMIT` in place of their `Engine` equivalents
- **AND** `<Motor as Other>::Output` and `Other::LIMIT` uses unrelated to the move keep their original bytes

#### Scenario: Keep a shared import

- **WHEN** a module needs `Control` for `motor.reset()` and still uses `Engine` for `motor.start()`
- **THEN** review adds the needed import, retains `Engine` and preserves the implementation each call reaches

#### Scenario: A new default changes an existing use

- **WHEN** giving `Rectangle` the default makes an existing `rect.is_empty()` call ambiguous or redirects it
- **THEN** Ardent identifies the call and refuses approval even though the move needs no edit to the rectangle’s block

#### Scenario: Check the destination trait itself

- **WHEN** a default calls a method available only on the source trait, a signature loses access to `Self::Output` or an
  associated constant would invalidate an existing `dyn Control` use
- **THEN** Ardent reports the affected dependency or use and leaves every file intact
