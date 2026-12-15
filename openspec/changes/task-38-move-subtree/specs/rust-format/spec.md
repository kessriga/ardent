## ADDED Requirements

### Requirement: Move one Rust declaration within its crate

The Rust package SHALL offer `>rust.move` backed by `@rust.move` for eligible module-level free functions, structs,
enums, constants, statics and type aliases. Destinations SHALL include eligible inline modules, file-backed modules and
the crate root within the same crate. Only the declaration and its descendants SHALL relocate. All existing
implementations and dependencies SHALL stay in place.

#### Scenario: Move a documented declaration

- **WHEN** a caller moves an attributed free function from an inline module into a tracked module file
- **THEN** its documentation, attributes, signature and body move together and it appears at the destination node path
- **AND** moving a struct or enum preserves its fields or variants, leaving inherent and trait `impl` blocks at their
  original locations

#### Scenario: Reject unsupported selections

- **WHEN** a caller selects a method, trait member, module or nested function, or chooses a destination in another crate
- **THEN** discovery offers no such relocation and a direct request preserves the workspace
- **AND** disabling the server cannot expose an unchecked structural alternative for the same move

### Requirement: Preserve Rust bindings in both directions

Rust Move SHALL resolve affected uses and dependencies before relocation and verify their bindings in the proposed
workspace. It SHALL repair paths and imports needed by the declaration, implementations and callers. It SHALL preserve
unrelated uses and reject unresolved, ambiguous or changed bindings. A public path change SHALL warn about external
callers without adding an automatic compatibility re-export.

#### Scenario: Update project callers selectively

- **WHEN** `engine::reset` moves to `control` and a third file calls both `engine::reset()` and `spare::reset()`
- **THEN** the first call becomes `control::reset()` and the second stays byte-identical
- **AND** in another module `use crate::engine::reset` becomes `use crate::control::reset` and `reset()` keeps its
  target

#### Scenario: Preserve outgoing dependencies

- **GIVEN** a moved function uses a relative path, a parameter type and a method supplied by a trait in scope
- **WHEN** the destination has different imports
- **THEN** the preview includes the necessary path and import changes and all three uses retain their bindings
- **AND** a name collision that cannot be resolved safely blocks approval and identifies the conflict

#### Scenario: Retain the identity of an implemented type

- **WHEN** `Engine` moves from `engine` to `control` and both `impl Engine` and `impl Display for Engine` remain in
  `engine`
- **THEN** paths or imports in the original module identify the moved type in both blocks
- **AND** existing method calls still resolve to their original implementations

#### Scenario: Change a public path

- **WHEN** a move changes a publicly exported path
- **THEN** the preview warns that external code can break even if all project callers resolve
- **AND** the edit adds no compatibility `pub use` at the old location

### Requirement: Limit Rust visibility changes to verified needs

Rust Move SHALL check access along the entire module path. It SHALL preserve sufficient visibility and propose the
narrowest legal increase for each newly inaccessible item. A field or dependency SHALL require its own visibility edit
grant. Each proposed change SHALL identify the old and new scope and a use requiring access. An illegal or denied repair
SHALL block the entire move.

#### Scenario: A sibling module needs access to a private helper

- **GIVEN** `engine` and `control` share a parent below the crate root and `reset` calls a private helper in `engine`
- **WHEN** moving `reset` to `control` requires sibling access and the helper permits a visibility edit
- **THEN** the helper remains in `engine` and the preview proposes access limited to the common parent
- **AND** the preview names the call that requires the change and repairs its path

#### Scenario: An implementation still accesses a private field

- **WHEN** moving `Engine` would prevent its original implementation from reading `self.state` and the field denies a
  visibility edit
- **THEN** Ardent names the field and the blocked access and writes nothing
- **AND** granting the field edit allows a fresh review of the minimum necessary change

#### Scenario: The moved item is inaccessible through its parent

- **WHEN** widening the moved item alone cannot make its path accessible and there is no permitted repair
- **THEN** Ardent explains the inaccessible path without widening an unrelated module or applying a partial move
