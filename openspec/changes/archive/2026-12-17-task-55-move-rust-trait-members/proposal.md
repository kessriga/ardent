# Proposal

## Why

TASK-55 lets a reader move a Rust trait member without leaving implementations incomplete or redirecting existing calls.
For example, moving a default method from `Circle` to its existing supertrait `Shape` can give rectangles the method
while preserving each circle’s override.

## What Changes

- Select one method, associated type or associated constant on a trait. Choose another existing trait in the same crate
  through `>rust.move` or the hosted agent’s `@rust.move` action. Both callers see the same destinations and affected
  implementations.
- Require a matching destination implementation for every source implementation, including those that inherit a default.
  Move explicit definitions with the declaration. Leave inherited defaults implicit.
- Allow extra destination implementations only when the member supplies a default. Show which implementations gain it,
  even when their files need no edits.
- Repair imports and qualified uses. Reject conflicts, ambiguous matches and changes to existing bindings. Preserve
  generic bounds, supertrait relationships and all other trait requirements.
- Review all changes together. Check each move and receipt grant before writing. After sync, return the declaration’s
  new node path and preserve view entries and references for every moved node.

Move checks the proposed source changes. A successful move does not guarantee that the program compiles. The user or
agent runs the project’s build and tests after the refactoring.

Extract Trait, creating or deleting traits or implementation blocks, moving a single override independently and moving a
declaration across crates are out of scope.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `rust-format` defines which traits can receive a member and how to preserve its implementations and uses.
- `format-components` lets the Rust format plugin propose related moves for the host to verify together.
- `source-actions` extends one reviewed relocation to cover each related subtree, its permissions and its node paths.

## Impact

The Rust format plugin and release package, component interface, `ardent-format` host, `ardent-rust-move` worker and
`ardent-cli` review and sync paths change together. The outline and hosted agent keep one destination argument and one
approval. A public move can still break callers or implementations outside the reviewed project. The preview warns about
that risk.
