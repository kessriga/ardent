# Rust source action coverage

## MODIFIED Requirements

### Requirement: Create a named associated function

Creating `rust.fn` SHALL require the new function's `root.name`. The Rust plugin SHALL validate the whole value as one
Rust function identifier. For an eligible inherent implementation it SHALL insert a private associated function with the
supplied name, no parameters, no explicit return type and an empty body. It SHALL reject a name already used by an
explicit function or associated constant in the selected block.

#### Scenario: Insert into one of two inherent impls

- **WHEN** two inherent impls for different types appear in one file and a caller runs `create-node rust.fn reset` on
  the second
- **THEN** the second block gains `fn reset() {}` and sync shows a direct `rust.fn` child there
- **AND** the first block, existing comments, attributes and source outside the insertion keep their original bytes

#### Scenario: Use a raw identifier

- **WHEN** a caller supplies the valid Rust identifier `r#type` in an empty inherent impl
- **THEN** the inserted function is spelled `fn r#type() {}`

#### Scenario: Reject invalid or conflicting arguments

- **WHEN** the name is missing, contains Rust source beyond an identifier, collides with an explicit function or
  associated constant in that block, or the request includes an unexpected property
- **THEN** the caller receives the reason and Ardent preserves the source bytes

### Requirement: Create a free function in an inline module

The Rust plugin SHALL grant `create-node rust.fn` to `rust.mod` and offer function creation when the selected module has
an inline body. It SHALL apply the same name and initialization checks as for an associated function, insert a private
free function immediately before the closing brace and preserve surrounding bytes. It SHALL reject a name used by a
function, constant, static, tuple struct or unit struct declared directly in that body.

#### Scenario: Create in a nested module

- **WHEN** a caller runs `create-node rust.fn report` on `mod morning` within `mod log`
- **THEN** sync exposes `fn report` as a direct child of `mod morning` and sibling modules keep their source bytes

#### Scenario: Select an external module declaration

- **WHEN** a caller selects `mod morning;` in a source file
- **THEN** discovery offers no function creation and a submission leaves both files untouched

## ADDED Requirements

### Requirement: Grant Rust child types on their eligible parents

The packaged Rust tags SHALL grant the following child types. Discovery SHALL intersect each grant with a location where
one insertion can produce one new direct child of the requested type. It SHALL preserve existing children, their
parentage and their source. Every listed child is a Rust type tag. The plugin SHALL describe the prospective child in
this source form and validate its initialization values before writing.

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

#### Scenario: Resolve required properties of a field

- **WHEN** the reader chooses `rust.field` under a braced struct, union or braced variant
- **THEN** preview requests the new field's `root.name` followed by `rust.field.declared-type`
- **WHEN** the parent is a tuple struct or tuple variant
- **THEN** the format supplies the field's name and preview requests only `rust.field.declared-type`
- **AND** an omitted type prevents completion. Invalid types, unexpected bindings and duplicate field names leave source
  unchanged

#### Scenario: Initialize a union and its first field

- **WHEN** a caller selects `rust.union` on an eligible parent
- **THEN** preview requests `root.name` on the union, and `root.name` and `rust.field.declared-type` on its first field
- **AND** completing the preview with those values produces one direct union child containing the named, typed field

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
