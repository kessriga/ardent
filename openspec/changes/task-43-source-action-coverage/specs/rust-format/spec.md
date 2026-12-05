# Rust source action coverage

## ADDED Requirements

### Requirement: Grant Rust child types on their eligible parents

The packaged Rust tags SHALL grant the following child types. Discovery SHALL intersect each grant with a location where
one insertion can produce one new direct child of the requested type. It SHALL preserve existing children, their
parentage and their source. Every listed child is a Rust type tag. The plugin SHALL advertise and validate the arguments
for the concrete parent before writing.

#### Scenario: Discover the Rust parent and child pairs

- **WHEN** either caller inspects a parent in the following table
- **THEN** it receives the applicable choices in the corresponding row

| Parent | Child types |
| --- | --- |
| File, inline module, written function body | mod, inherent-impl, trait-impl, trait, fn, struct, enum, union, const, static, type, macro, extern |
| Inherent impl or trait declaration | fn, const, type |
| Extern block | fn, static, type where supported by the packaged grammar |
| Struct with a field list, union, variant with a field list | field |
| Enum | variant |
| Function parameter list | parameter, receiver where the enclosing method permits one |
| Function generic parameter list | generic |
| Function where clause | where-predicate |
| Declarations accepting an attached outer annotation, including annotated fields, variants, generics and parameters where the scanner attaches it | attribute, doc-comment |
| File or written scope where the scanner assigns an inner annotation directly to that scope | attribute, doc-comment |

- **AND** a declared module with no inline body and a trait impl offer no function creation
- **AND** an existing required function part such as `params` is never offered as a second child of the function
- **AND** a source-free child requires a plugin-provided insertion point and a rescan proving that it gained the
  requested direct child

#### Scenario: Choose arguments for a field

- **WHEN** the reader chooses `rust.field` under a braced struct, union or braced variant
- **THEN** the required trailing arguments are `name` followed by `declared-type`
- **WHEN** the parent is a tuple struct or tuple variant
- **THEN** the sole required argument is `declared-type`
- **AND** the host rejects an omitted type, a malformed type, an extra argument or a duplicate field name without
  changing source

#### Scenario: Create in a delimited list

- **WHEN** the selected parent is `struct Counters { total: usize }` and the caller supplies `rust.field`, `count`,
  `u32`
- **THEN** sync shows a direct field named `count` whose declared type is `u32`, with any necessary separator introduced
  by the insertion
- **AND** the original field, comments, attributes and line endings retain their bytes

### Requirement: Grant edits to Rust declaration properties

The Rust plugin SHALL offer the following source properties when the selected syntax supplies a writable value or an
established insertion point. It SHALL validate a replacement against its Rust syntax and preserve surrounding source.
Qualification SHALL use the tag that declares the property.

#### Scenario: Discover the Rust property choices

- **WHEN** either caller inspects the source forms below
- **THEN** the applicable editable properties include the following

| Source form | Property |
| --- | --- |
| Function, module, struct, union, enum, trait, named field, static, const, type, variant, named generic, macro, single-identifier input | root.name |
| Declaration with its own legal visibility modifier | rust.vis-item.visibility |
| Function or function signature | rust.fn.return-type |
| Named or tuple field, static, const, type alias or assigned associated type, const generic, typed parameter including an explicitly typed receiver | declared-type on its declaring tag |
| Simple parameter binding | rust.parameter.binding-mutable |
| Method receiver | rust.receiver.receiver-form |
| Type or lifetime generic with applicable bounds | rust.generic.bound |

- **AND** a tuple field has no identifier edit, an enum variant field has no visibility edit, and a trait method has no
  independent visibility edit
- **AND** changing a declaration name leaves references elsewhere untouched

#### Scenario: Change a created field's declared type

- **WHEN** either caller creates a field under its struct and sets its declared type to `Option<u64>` at the returned
  node path and revision
- **THEN** sync shows the requested value on that field and preserves adjacent fields, attributes and comments
- **AND** direct submission of an invalid or disabled type edit preserves the file byte for byte
