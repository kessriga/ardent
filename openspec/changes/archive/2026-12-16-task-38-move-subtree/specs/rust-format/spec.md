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

### Requirement: Check the identity and access of Rust uses in both snapshots

Rust Move SHALL verify the owning crate, caller sites and dependency targets against the reviewed relocation and repairs
using the bundled semantic engine. Missing evidence, a changed binding or an unapproved loss of access SHALL block the
move.

#### Scenario: A caller in a conditional module

- **GIVEN** a tracked module can call the declaration in a feature configuration the worker cannot analyze
- **WHEN** both snapshots omit the caller
- **THEN** the worker reports incomplete coverage with the affected source path and Ardent makes no edits

#### Scenario: A unit test uses a local development dependency

- **WHEN** a library or binary test imports a module through a local development dependency
- **THEN** the worker includes that consumer when checking callers and glob imports
- **AND** Ardent blocks a move that changes the glob even if the test never names the declaration

#### Scenario: A test helper depends on the library it tests

- **WHEN** the library uses a local development dependency that depends on the library
- **THEN** the worker links the helper to the ordinary library and the unit tests to the helper
- **AND** it checks both consumers without reporting a dependency cycle

#### Scenario: A version dependency can resolve to a local patch

- **WHEN** a workspace patch points to a reviewed library that a consumer imports under another name
- **THEN** the worker checks the consumer or reports incomplete evidence
- **AND** a change to the consumer’s glob import blocks the move

#### Scenario: Unrelated source does not block a move

- **WHEN** an unrelated crate uses a module path override or an unrelated item has a platform condition
- **AND** the worker can rule out shared ownership and affected bindings
- **THEN** those sources alone do not prevent verification
- **AND** a glob import from the standard library alone does not block the move

#### Scenario: A test keeps an import alive

- **WHEN** an import would lose its last ordinary use but a unit test still uses it
- **THEN** the worker reports the unused import in the ordinary build

#### Scenario: A call still compiles after binding to another function

- **WHEN** a call in the moved declaration resolves to a different function with the same name and signature
- **THEN** Ardent rejects the move even if both versions compile

#### Scenario: Wider visibility changes an existing method call

- **GIVEN** a caller uses a trait method because the inherent method is private
- **WHEN** a visibility repair would redirect the call to the inherent method
- **THEN** Ardent rejects the move even if both methods have the same signature
- **AND** an explicitly qualified trait call that keeps its binding does not block the move

#### Scenario: A visibility repair also removes an unused import

- **GIVEN** the moved function is the sole user of a private import from a parent module
- **WHEN** the move requires wider visibility for the imported helper and the host approves removing the import
- **THEN** the worker allows that reference to disappear and checks that every remaining use still resolves to the
  helper

#### Scenario: A glob import gains or loses a declaration

- **WHEN** a glob import gains or loses the moved declaration or a dependency whose visibility changes
- **THEN** Ardent rejects the move before writing
- **AND** a glob in an unrelated module whose imports stay the same does not by itself block the move

#### Scenario: A tracked dependent imports a module with a glob

- **GIVEN** a tracked binary or local dependency consumer imports a public module with a glob
- **WHEN** a move in the library would add or remove a declaration from that glob
- **THEN** Ardent rejects the move even if the dependent never names the declaration directly
- **AND** an unaffected glob does not prevent the move

#### Scenario: A repair would leave an unused import

- **WHEN** a path repair removes the last use of a module import or the moved call was the last use of a trait imported
  as `_`
- **THEN** Ardent blocks the move unless review includes an authorized removal of that import
- **AND** if another use remains, the import stays in place

#### Scenario: A local binding would shadow a static

- **WHEN** moving a static would make a parameter or a local binding shadow it in the destination
- **THEN** Ardent rejects the move before writing even if neither binding has any references

#### Scenario: A helper returns a trait object

- **WHEN** a helper returns `&dyn Hidden` and the moved caller would lose access to `Hidden`
- **THEN** Ardent rejects the move even if the caller discards the result

#### Scenario: A struct update uses an implicit field

- **WHEN** an existing update constructs the moved type through an alias or `Self` and copies a private field
- **THEN** Ardent rejects the move if that field becomes inaccessible
- **AND** the same check succeeds when the field remains accessible

#### Scenario: A helper returns a value through an alias

- **GIVEN** a moved function calls a helper that returns a value through a private type alias
- **WHEN** the function never names the alias and the underlying type remains accessible
- **THEN** the alias stays private and the call can move
- **AND** if the underlying type becomes inaccessible, Ardent rejects the move even when the caller discards the result

#### Scenario: An argument gets its type from a parameter

- **WHEN** the moved function passes `&[]` to a helper that expects a slice
- **THEN** Ardent checks the resolved element type for access at the destination
- **AND** an inaccessible or unresolved element type blocks the move

#### Scenario: An inferred result becomes private

- **WHEN** a caller uses a value whose type would become inaccessible after relocation
- **THEN** Ardent blocks the move unless an authorized repair preserves access, even if the caller never names the type

#### Scenario: A caller stores a function value

- **WHEN** a caller stores a function whose parameter or result contains the moved type
- **THEN** Ardent checks that the caller retains access to that type even if it never calls the function

#### Scenario: A macro in an unaffected sibling

- **GIVEN** a sibling module has no access to a private field before or after a move
- **WHEN** the sibling calls a logging macro
- **THEN** that call alone does not block the move

#### Scenario: The worker cannot verify all consumers

- **WHEN** a module loses access to a type or field and an unresolved alias, conditional caller, macro or missing module
  file prevents verification
- **THEN** Ardent reports the missing evidence and leaves the files unchanged

#### Scenario: A package names its workspace explicitly

- **WHEN** a package inherits its edition and names the workspace with a relative path inside the reviewed project
- **THEN** the Rust guest and worker use that workspace’s edition for the package’s targets
- **AND** an unrelated member using that setting does not block a verified move

#### Scenario: A file belongs to two targets

- **GIVEN** a library includes `mod tool;` and a binary target names `./tool.rs` as its root
- **WHEN** a reader selects the binary entry point in `tool.rs`
- **THEN** the Rust guest and worker recognize both owners and prevent the move

#### Scenario: A module also serves as a Cargo target root

- **WHEN** a file in a library or binary also serves as an example, integration test, benchmark or build script root
- **THEN** Ardent blocks relocation from that file and preserves the other target’s entry point

#### Scenario: A manifest lists targets in an inline array

- **WHEN** the manifest uses an inline array such as `bin = [{ name = "tool", path = "tool.rs" }]`
- **THEN** the guest and worker apply the same ownership checks as for `[[bin]]`
- **AND** the move leaves the Cargo manifest unchanged

#### Scenario: A Rust 2015 package lists a binary

- **WHEN** a Rust 2015 package lists a binary and omits `autobins`
- **THEN** the guest and worker use the listed binaries without adding automatic targets
- **AND** they honor explicit target editions and an explicit `autobins = true`
