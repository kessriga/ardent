# Reorder Rust siblings

## ADDED Requirements

### Requirement: Reorder every source-backed Rust sibling sequence

The Rust format plugin SHALL support each sibling placement allowed by Rust syntax that preserves the outline's nodes
and parentage. This includes mixed items at file scope, in inline modules and in function bodies, members of traits,
inherent and trait impls and extern blocks, named and tuple fields, union fields, enum variants, function parameters,
generics, where predicates and sibling annotations.

#### Scenario: Move declarations of different kinds

- **WHEN** a caller moves a documented struct before a function in a module, or an associated constant after a method in
  a trait impl
- **THEN** the selected declaration moves with its outer doc comments, attributes and descendants, and other items
  retain their order and source

#### Scenario: Reorder fields and variants at list boundaries

- **WHEN** a caller places the last named struct field first, the first tuple field last, or a variant with fields
  before another variant
- **THEN** sync reports the requested order, the fields stay with their owner, and required commas still separate the
  entries even when the last entry originally had no trailing comma

#### Scenario: Reorder a function's written declarations

- **WHEN** a caller moves a parameter, generic parameter, where predicate or annotation past a legal sibling in its
  sequence
- **THEN** sync shows the new order, each declaration retains its contents and attachments, and call sites keep their
  original bytes

#### Scenario: Reject a position fixed by Rust syntax

- **WHEN** a caller tries to place a receiver after an ordinary parameter or move a synthetic empty function part
- **THEN** the placement is unavailable and direct submission preserves the source

#### Scenario: Preserve the block that owns a declaration

- **WHEN** two local declarations appear as siblings in the outline but their source belongs to different lexical blocks
- **THEN** a placement that would move either declaration into the other's block is unavailable, and direct submission
  preserves the source

### Requirement: Expose Rust documentation text as node content

The Rust component SHALL supply a documentation comment’s text as `node.content`. It SHALL expose types such as
`rust.fn` and `rust.file` as structural types and `rust.vis-item` as a mixin.

#### Scenario: Read a documented function

- **WHEN** a function starts with `/// Reads the gauge.`
- **THEN** its documentation comment supplies `Reads the gauge.` as `node.content` and the function leaves its own
  `node.content` unset
