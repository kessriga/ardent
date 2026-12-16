# Spec Delta

## MODIFIED Requirements

### Requirement: Move one Rust declaration within its crate

The Rust package SHALL offer `>rust.move` backed by `@rust.move` for eligible module-level free functions, structs,
enums, constants, statics and type aliases. These items SHALL move to eligible inline modules, file-backed modules or
the crate root in the same crate. Inherent methods and associated functions SHALL move only between compatible inherent
`impl` blocks. Only the declaration and its descendants SHALL relocate. Implementations and dependencies SHALL stay in
place.

#### Scenario: Move a documented declaration

- **WHEN** a caller moves an attributed free function from an inline module into a tracked module file
- **THEN** its documentation, attributes, signature and body move together and it appears at the destination node path
- **AND** moving a struct or enum preserves its fields or variants, leaving inherent and trait `impl` blocks at their
  original locations

#### Scenario: Reject unsupported selections

- **WHEN** a caller selects a trait member, trait implementation member, associated constant or type, module or nested
  function, or chooses a destination in another crate
- **THEN** discovery offers no such relocation and a direct request preserves the workspace
- **AND** disabling the server cannot expose an unchecked structural alternative for the same move

## ADDED Requirements

### Requirement: Choose a compatible inherent implementation

For a function in an inherent `impl`, with or without a receiver, the outline and hosted agent SHALL offer the same
permitted destination node paths in the same crate. Each destination SHALL be another inherent `impl` for the same
resolved type with equivalent generic arguments and bounds. Direct requests SHALL enforce the same checks. If Ardent
cannot establish compatibility, it SHALL exclude the destination and reject the request without writing.

#### Scenario: Distinguish repeated labels within a module

- **GIVEN** two `impl Engine` blocks in one module and an `impl Display for Engine`
- **WHEN** a reader or agent asks where to move `fn reset(&mut self)` from the first inherent block
- **THEN** both offer the second block by its distinct node path and omit the original block and the trait block
- **AND** neither a module nor a file root can receive the method, and a free function cannot move into either block

#### Scenario: Distinguish an inherent function from the binary entry point

- **GIVEN** a binary defines a free `fn main()` and an inherent function named `main` on `E`
- **WHEN** a caller asks where to move each function
- **THEN** only the inherent function can move to another compatible `impl E`, with or without a receiver

#### Scenario: Ignore a trailing comma in generic arguments

- **WHEN** a reader moves a method from `impl<T> E<T>` to `impl<U> E<U,>`
- **THEN** the trailing comma leaves the destination eligible
- **AND** `impl<U> E<(U,)>` remains ineligible because its argument is a tuple

#### Scenario: Reject lookalikes even without callers

- **WHEN** a destination names a different module’s `Engine`, specializes `Engine<T>` to `Engine<u8>`, or adds or
  removes a `Clone` bound in the header or a `where` clause
- **THEN** neither caller sees that destination, even for an unused function
- **AND** a direct request reports the incompatible destination and leaves all files intact

### Requirement: Preserve the meaning of enclosing parameters

Rust Move SHALL match enclosing parameters by their role in the resolved type and constraints. For equivalent parameters
with different names, it SHALL rewrite only uses bound to those parameters in the moved function. It SHALL reject a move
with ambiguous correspondence, name capture or a change to the meaning of `Self`.

#### Scenario: Move a constructor between equivalent generic blocks

- **GIVEN** `impl<T: Clone> Engine<T>` defines `fn new(value: T) -> Self` and the destination is
  `impl<Item> Engine<Item> where Item: Clone`
- **WHEN** the reader moves `new`
- **THEN** the preview shows `fn new(value: Item) -> Self` and changes uses of the same `T` in the body and function
  bounds to `Item`
- **AND** both headers, unrelated names, comments and string literals retain their original bytes

#### Scenario: Keep labels separate from lifetimes

- **GIVEN** a method uses its enclosing lifetime `'a` as both `'a` and `'r#a` and contains `'a: loop { break 'a; }`
- **WHEN** the method moves to an implementation that calls the lifetime `'b`
- **THEN** both lifetime uses become `'b` and the loop label and its reference stay unchanged

#### Scenario: Repeat an enclosing bound on the function

- **GIVEN** both blocks in one module require `Clone` on the same type parameter
- **WHEN** a function with `where T: Clone` moves to the block that names the parameter `Item`
- **THEN** the preview shows `where Item: Clone` and the corresponding outline label
- **AND** a change to that label without the verified substitution prevents publication

#### Scenario: Verify two changes in one predicate

- **GIVEN** a method at the crate root uses `where T: Bound` and the root defines the public trait `Bound`
- **WHEN** the method moves into a child module whose implementation names the parameter `Item`
- **THEN** Ardent accepts the outline label `Item: crate::Bound` only when both the parameter and path changes match the
  verified edits

#### Scenario: Move a generic function out of a private module

- **GIVEN** a private nested module contains `impl<T> crate::E<T>` and the crate root contains `impl<Item> E<Item>`
- **WHEN** the reader moves `pub fn moved(x: r#T) -> T { x }` to the root implementation
- **THEN** both uses become `Item` and the source module remains private

#### Scenario: A function parameter would capture a replacement

- **WHEN** moving `fn pair<U>(value: T, other: U)` from `impl<T> Engine<T>` to `impl<U> Engine<U>` would give two
  parameters the same name
- **THEN** Ardent rejects the move without renaming the function’s own parameter or writing either block

#### Scenario: Detect conflicts across equivalent spellings

- **WHEN** a function declares `'r#b` and the destination declares `'b`, or their type parameters differ only in Unicode
  normalization
- **THEN** Ardent rejects the move even if the function never uses the conflicting parameter

#### Scenario: A const parameter would capture a pattern

- **GIVEN** a method in `impl<const N: usize> E<N>` contains `let M = 1`
- **WHEN** the destination declares `impl<const M: usize> E<M>`
- **THEN** the outline and agent omit that destination and a direct request leaves both blocks unchanged

### Requirement: Review one inherent function move

Rust Move SHALL preserve the receiver, signature, bounds, body, attributes and documentation except for verified
repairs. It SHALL verify field access and call targets in both snapshots, present every edit in one review, keep both
blocks and return the moved function’s node path after sync. Cancellation before publication SHALL leave source files
and views unchanged.

#### Scenario: Move the last method across files

- **GIVEN** a documented, attributed `reset` is the only item in a block with its own documentation and view entry
- **WHEN** the reader approves a move into another file’s compatible block in the same crate
- **THEN** the original block remains empty with its documentation and view entry, and the destination contains `reset`
  exactly once with its receiver, documentation and attributes
- **AND** the outline selects the moved method after sync and the agent receives the same resulting node path

#### Scenario: Preserve call targets without rewriting callers

- **WHEN** moving `reset` or `new` between compatible blocks leaves the type’s public path unchanged
- **THEN** `engine.reset()`, `Engine::reset(&mut engine)`, `Engine::new()` and `Self::new()` keep their spelling and
  targets, and unrelated methods with the same names keep their callers
- **AND** the review shows no public path warning solely because the containing block changes

#### Scenario: Move within the same module

- **WHEN** a method calls `helper()` through a simple or grouped import and moves between blocks in the same module
- **THEN** the import and call retain their spelling and Ardent verifies that the call still resolves to the same
  function

#### Scenario: Check access and dispatch together

- **WHEN** a move across modules needs a visibility repair for `self.state`
- **THEN** review includes the permitted minimum repair with the move and cancellation writes nothing
- **AND** if the grant is missing, a field cannot be resolved or a call would switch implementations, Ardent reports the
  conflict and offers no approval
