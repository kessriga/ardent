# rust-format Specification

## Purpose

Defines the packaged Rust format plugin: its name, version, and default file patterns, which items and members of a Rust
file become nodes of the outline, their kinds and labels, and which doc comments and attributes belong to a node.

## Requirements

### Requirement: Plugin identity

The packaged Rust format component SHALL have the name `rust` and the version `0.1.0`. Its default file pattern SHALL be
`*.rs`.

#### Scenario: Stamp of a Rust file

- **WHEN** a sync scans `src/engine.rs` with the installed Rust component
- **THEN** the stamp of its structure file has `format: rust` and `format_version: 0.1.0`

### Requirement: Item nodes

Each of these items SHALL be a node of the kind in parentheses: module (`mod`), impl block (`impl`), trait (`trait`),
function or function signature (`fn`), struct (`struct`), enum (`enum`), union (`union`), constant (`const`), static
(`static`), type alias or associated type (`type`), `macro_rules!` macro (`macro`), and extern block (`extern`). An item
at any depth SHALL be a node, also an item inside a function body.

#### Scenario: Structure of the spec example

- **WHEN** a sync scans the Rust example of the spec `ardent-schemas`, under "Structure nodes"
- **THEN** the outline has the nodes `src/engine.rs#struct Engine` and `src/engine.rs#struct Engine/files`
- **AND** the nodes `src/engine.rs#impl Engine`, `src/engine.rs#impl Engine/fn run`, and
  `src/engine.rs#impl Engine/fn reset` have the kinds, ranges, and fingerprints of the example

#### Scenario: Declared module

- **WHEN** `src/lib.rs` has the line `mod engine;`
- **THEN** the outline has the node `src/lib.rs#mod engine` with the kind `mod`

#### Scenario: Function inside a function body

- **WHEN** the function `fn run` in `src/lib.rs` defines a function `fn step` in its body
- **THEN** `fn step` has the node path `src/lib.rs#fn run/body/fn step`

### Requirement: Item labels

The label of an item node SHALL be its keyword and its name, such as `fn run`, `struct Engine`, `type Output`, or
`macro_rules! log`. Visibility, qualifiers such as `async`, `unsafe`, or `mut`, generic parameters, and the rest of the
item SHALL NOT be part of the label.

#### Scenario: Public async function with generics

- **WHEN** `src/lib.rs` has the item `pub async fn fetch<T: Send>(url: &str) -> T`
- **THEN** its node path is `src/lib.rs#fn fetch`

#### Scenario: Two functions with one name

- **WHEN** `src/lib.rs` has `#[cfg(unix)] fn home()` and then `#[cfg(windows)] fn home()`
- **THEN** their node paths are `src/lib.rs#fn home.1` and `src/lib.rs#fn home.2`

### Requirement: Impl block labels

The label of an impl block SHALL be `impl` and the implemented type, such as `impl Engine`. For a trait impl, it SHALL
be `impl`, the trait, `for`, and the type, such as `impl Display for Engine`. Generic parameters after `impl`, a `where`
clause, `unsafe`, and the `!` of a negative impl SHALL NOT be part of the label.

#### Scenario: Trait impl

- **WHEN** `src/engine.rs` has `impl<T: Clone> From<T> for Engine where T: Send`
- **THEN** its node path is `src/engine.rs#impl From<T> for Engine`

#### Scenario: Inherent impl and trait impl of one type

- **WHEN** `src/engine.rs` has `impl Engine` and `impl Default for Engine`, each with a function `fn new`
- **THEN** the functions have the node paths `src/engine.rs#impl Engine/fn new` and
  `src/engine.rs#impl Default for Engine/fn new`

### Requirement: Extern block labels

The label of an extern block SHALL be the keyword `extern` and its ABI string when it has one, such as `extern "C"`.

#### Scenario: Function in an extern block

- **WHEN** `src/ffi.rs` has `extern "C" { fn abs(x: i32) -> i32; }`
- **THEN** the function has the node path `src/ffi.rs#extern "C"/fn abs`

### Requirement: Nesting of items

An item SHALL be a child of the nearest other node whose range contains it, as defined by the "Parent by containment"
rule in the `outline` spec. This includes items declared inside a function parameter's type. An item at the top of the
file SHALL be a child of the root node.

#### Scenario: Function in an inline module

- **WHEN** `src/lib.rs` has `mod tests { fn helper() {} }`
- **THEN** the function has the node path `src/lib.rs#mod tests/fn helper`

#### Scenario: Items of a trait

- **WHEN** `src/scan.rs` has `trait Scan { type Output; const LIMIT: usize; fn scan(&self) -> Self::Output; }`
- **THEN** the outline has the nodes `src/scan.rs#trait Scan/type Output`, `src/scan.rs#trait Scan/const LIMIT`, and
  `src/scan.rs#trait Scan/fn scan`

#### Scenario: A constant in a function parameter's type

- **WHEN** `src/lib.rs` contains `fn f(input: [u8; { const N: usize = 1; N }]) {}`
- **THEN** the constant has the node path `src/lib.rs#fn f/params/input/const N`

### Requirement: Fields and variants

Each field of a struct, a union, or an enum variant SHALL be a node of the kind `field`, with the field name as its
label. A field of a tuple struct or a tuple variant SHALL have the label `field`. Each enum variant SHALL be a node of
the kind `variant`, with the variant name as its label.

#### Scenario: Named field

- **WHEN** `src/engine.rs` has `pub struct Engine { files: Vec<String> }`
- **THEN** the field has the node path `src/engine.rs#struct Engine/files` and the kind `field`

#### Scenario: Enum with a struct variant and a tuple variant

- **WHEN** `src/entry.rs` has `enum Entry { File, Dir { path: PathBuf }, Link(PathBuf, bool) }`
- **THEN** the outline has the nodes `src/entry.rs#enum Entry/File`, `src/entry.rs#enum Entry/Dir/path`,
  `src/entry.rs#enum Entry/Link/field.1`, and `src/entry.rs#enum Entry/Link/field.2`

### Requirement: Doc comments and attributes

Outer attributes and doc comments on outlined declarations, including fields, variants and parameters, SHALL be direct
children in source order with kinds `attribute` and `doc-comment`. The declaration SHALL start at its first annotation.
Blank lines and ordinary comments SHALL preserve attachment. Ordinary comments SHALL have no nodes. Inner attributes and
doc comments SHALL belong to the enclosing scope.

#### Scenario: Recognize Rust annotation spellings

- **WHEN** an outlined declaration has an outer attribute (`#[...]`) or outer doc comment (`///` or `/** */`)
- **THEN** each appears under the declaration
- **AND** inner attributes (`#![...]`) and inner doc comments (`//!` or `/*! */`) appear under their enclosing scope

#### Scenario: Documented struct

- **WHEN** a file starts with `/// The engine.`, `#[derive(Debug)]` and `pub struct Engine;` on successive lines
- **THEN** the struct starts at byte zero and its first two children are the doc comment and the attribute

#### Scenario: Edited doc comment

- **WHEN** only the doc comment of `fn run` changes
- **THEN** the function fingerprint changes

#### Scenario: Ordinary comment between a doc comment and its item

- **WHEN** `/// Runs it.` and `fn run() {}` have an ordinary comment between them
- **THEN** the function starts at the doc comment and owns it as its first child

#### Scenario: Ordinary comment between an attribute and its function

- **WHEN** an ordinary comment precedes `#[cfg(any())]` and another ordinary comment separates it from `fn hidden`
- **THEN** removing the function removes the attribute and the intervening comment, preserves the preceding comment, and
  leaves the next function's bytes intact

#### Scenario: Delete one annotation

- **WHEN** a reader deletes the first attribute of an indented method with an ordinary comment before its signature
- **THEN** the method survives, its range starts at its next annotation or signature, and the comment keeps its bytes

#### Scenario: Attribute on a tuple field

- **WHEN** a file contains `struct Id(#[serde(skip)] pub u64);`
- **THEN** the field starts at its attribute and contains that attribute as a child

#### Scenario: Document a module from the inside

- **WHEN** an inline module begins with `//! Engine.` and `#![allow(unused)]` before its first item
- **THEN** both are direct children of the module in source order

### Requirement: Rust code that is not a node

`use` declarations, `extern crate` items, macro invocations, and the statements and expressions in a function body SHALL
NOT be nodes. Their text SHALL stay in the range of the node that contains them.

#### Scenario: Imports and statements

- **WHEN** `src/main.rs` has `use std::fs;` and `fn main() { let text = fs::read_to_string("a").unwrap(); }`
- **THEN** the function has its four named children, and the statement is visible in the preview of
  `src/main.rs#fn main/body`

### Requirement: Documented parser limit

The Rust plugin documentation SHALL identify the Rust 2024 `safe` item syntax in `unsafe extern` blocks that
tree-sitter-rust 0.24.2 rejects. It SHALL explain how this affects sync.

#### Scenario: Valid declaration rejected by the grammar

- **WHEN** a user looks up the diagnostic for `unsafe extern "C" { pub safe fn f(); }`
- **THEN** the documentation identifies the grammar limitation and explains that sync keeps the last good structure and
  exits with status 1

### Requirement: Rust syntax categories

The packaged Rust format plugin SHALL distinguish keywords, string literals and comments in the source.

#### Scenario: Keyword text inside strings and comments

- **WHEN** a function body contains `let label = "fn"; // let`
- **THEN** the first `let` has the keyword style, the quoted literal has the string style and the trailing comment has
  the comment style

### Requirement: Applicable declaration properties

The Rust format plugin SHALL opt a declaration’s written visibility into inline display as `visibility`. It SHALL expose
the declared type on statics, constants and fields, and the assigned type on a type alias, as inline `declared-type`. It
SHALL omit absent or inapplicable values. A function's written return type SHALL appear inline as `return-type` on the
function itself.

#### Scenario: Public static and private field

- **WHEN** the reader opens properties on `pub static EAST_FIELD: Gauge = Gauge::new();` and on a private field
  `count: usize`
- **THEN** `static EAST_FIELD` shows `visibility: pub` and `declared-type: Gauge`, and `count` shows
  `declared-type: usize` inline

#### Scenario: Restricted visibility and inherited visibility

- **WHEN** the reader inspects `pub(crate) enum State { Ready }`
- **THEN** `enum State` shows `visibility: pub(crate)` and its variant `Ready` has no visibility property

### Requirement: Selectable function signature children

Every function definition or signature SHALL contribute four named direct children in source order: `generic-params`,
`params`, `where`, and `body`. Each child SHALL preview its written syntax, including delimiters. Omitted parts SHALL
have an empty preview. The `rust.fn` definition SHALL set both extension permissions to false.

#### Scenario: Inspect a generic function

- **WHEN** the reader expands `pub fn find<T: Lookup>(key: &str) -> Option<T> { todo!() }`
- **THEN** `generic-params/T` previews `T: Lookup` and shows its bound, and `params/key` previews `key: &str` and shows
  its declared type
- **AND** the function shows `return-type: Option<T>` and has no return child
- **AND** `body` previews `{ todo!() }`, and the function retains its visibility and type

#### Scenario: Explicit unit return

- **WHEN** a trait declares `fn first() -> ();` and `fn second();`
- **THEN** the first function shows `return-type: ()` and the second has no return-type value
- **AND** each has an empty `body` child

#### Scenario: Empty function

- **WHEN** the reader opens an untagged `fn ping() {}`
- **THEN** its only direct children are `generic-params`, `params`, `where`, and `body`
- **AND** their previews are respectively empty, `()`, empty and `{}`

#### Scenario: An item in a where clause

- **WHEN** the function is `fn f() where [(); { const N: usize = 1; N }]: Sized {}`
- **THEN** its `where` child contains one predicate and selecting the predicate previews
  `[(); { const N: usize = 1; N }]: Sized`
- **AND** the `const N` node is a direct child of that predicate
- **AND** its `body` previews only `{}`

#### Scenario: A declaration inside a return type

- **WHEN** a function's return type contains an array length with a local constant `M`
- **THEN** the function shows the full written type and contains a selectable `const M` node directly beneath it

### Requirement: Written properties of signature parameters

The Rust format plugin SHALL opt each input’s written type into inline display, including an explicit receiver type. It
SHALL label a receiver `self` and omit its `declared-type` property for shorthand forms. A const generic SHALL show its
`declared-type`. A type or lifetime parameter with bounds written on the parameter SHALL show them as `bound`.

#### Scenario: Compare receivers

- **WHEN** the reader inspects methods declared with `&mut self` and `self: Box<Self>`
- **THEN** each has a `params/self` node that previews the entire receiver declaration
- **AND** only the second receiver shows `declared-type: Box<Self>`

#### Scenario: Lifetime and const generic

- **WHEN** a function declares `<'a, const N: usize>`
- **THEN** its `generic-params` child contains selectable children labeled `'a` and `N`
- **AND** `'a` has no inline properties and `N` shows `declared-type: usize`

### Requirement: Visibility defaults for function parts

The Rust format SHALL set `show-when-empty` to false for `generic-params`, `params`, `where` and `body`. An omitted
part, an empty parameter list and an empty block SHALL count as empty. Spaces and line breaks between empty delimiters
SHALL preserve emptiness. A comment or statement in a part SHALL count as source content.

#### Scenario: Plain function

- **WHEN** the source is `fn ping() {}` and none of its parts has additional content
- **THEN** the browser shows the function without any part rows and its outline model still contains all four part nodes

#### Scenario: Written unit, parameters and a constraint

- **WHEN** the source is `fn ping<T>(x: T) -> () where T: Copy { /* deliberate */ }`
- **THEN** all four part rows appear, including the comment-only body, and the function shows `return-type: ()`

#### Scenario: Hide only empty parts of a signature

- **WHEN** the source is `trait C { fn ping( ) -> (); }`
- **THEN** the browser hides all four part rows and the function shows `return-type: ()` inline when its properties are
  open

### Requirement: Select individual function where predicates

For each predicate in a function definition or signature's where clause, the Rust format SHALL emit one direct
`rust.where-predicate` child in source order. The label SHALL show the full predicate with normalized whitespace. The
source preview SHALL preserve the written predicate and exclude its separating comma.

#### Scenario: Inspect compound bounds in a signature

- **WHEN** a trait method declares `where T: Read + Send, U: Write`
- **THEN** its `where` node has two selectable children labeled `T: Read + Send` and `U: Write`
- **AND** selecting the first previews both bounds together

#### Scenario: Omit the where clause

- **WHEN** a function omits its where clause
- **THEN** its empty `where` node has no predicate children

### Requirement: Refine implementation block types

The Rust format plugin SHALL give an inherent implementation the type `rust.inherent-impl` and a trait implementation
the type `rust.trait-impl`. Both SHALL derive from `rust.impl` and preserve the structural kind, label, node path and
source range. Only the inherent subtype SHALL declare and support `create-node rust.fn` for a block with a body.

#### Scenario: Distinguish two implementations for the same generic type

- **WHEN** a file contains `impl<T> Engine<T> {}` and `impl<T> Default for Engine<T> {}`
- **THEN** their type tags are `rust.inherent-impl` and `rust.trait-impl` respectively and only the first offers
  creation

### Requirement: Create a named associated function

Creating `rust.fn` SHALL require the new function's `system.root.name`. The Rust plugin SHALL validate the whole value
as one Rust function identifier. For an eligible inherent implementation it SHALL insert a private associated function
with the supplied name, no parameters, no explicit return type and an empty body. It SHALL reject a name already used by
an explicit function or associated constant in the selected block.

#### Scenario: Insert into one of two inherent impls

- **WHEN** two inherent impls for different types appear in one file and a caller runs
  `create-node rust.fn --name reset` on the second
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

- **WHEN** a caller runs `create-node rust.fn --name report` on `mod morning` within `mod log`
- **THEN** sync exposes `fn report` as a direct child of `mod morning` and sibling modules keep their source bytes

#### Scenario: Select an external module declaration

- **WHEN** a caller selects `mod morning;` in a source file
- **THEN** discovery offers no function creation and a submission leaves both files untouched

### Requirement: Set function visibility and return type

The Rust format plugin SHALL grant `set visibility` and `set return-type` by default on `rust.fn`. A caller SHALL be
able to insert a missing modifier or return annotation and replace a written value. Each input SHALL describe one
property value. Ardent SHALL preserve the body and all source outside the requested property edit. A successful edit
SHALL require neither a compiling function nor an inferred return expression.

#### Scenario: Write and replace visibility

- **WHEN** a caller sets `visibility` to `pub` on a private function, then sets it to `pub(crate)` using the refreshed
  revision
- **THEN** the function has exactly one visibility modifier, `pub(crate)`, and its attributes, parameters and body keep
  their bytes

#### Scenario: Write and replace the return type

- **WHEN** a caller sets `return-type` to `u32` on `fn reset() {}`
- **THEN** the result is `fn reset() -> u32 {}` and sync reports `return-type: u32` at the original function path
- **AND** setting it to `Result<u32, E>` on the refreshed revision replaces only the type and leaves the body empty

#### Scenario: Return before a where clause

- **WHEN** a caller sets a return type on an eligible function with a written where clause
- **THEN** the annotation appears between the parameter list and the where clause and the existing clause keeps its
  bytes

### Requirement: Remove an atomic Rust subtree

The Rust format plugin SHALL support deletion wherever it can remove a written node and its complete subtree in one edit
while preserving the surrounding Rust syntax and unrelated bytes. It SHALL include the annotations attached to the item
by the outline and any separators needed at the deletion boundary.

#### Scenario: Remove an annotated function

- **WHEN** a reader deletes a function with attached outer documentation, an attribute and a written body
- **THEN** all three disappear with the function, and an adjacent unrelated comment, sibling declaration and call site
  retain their original bytes

#### Scenario: Remove a container

- **WHEN** a reader deletes an impl containing two methods, a struct containing fields, or an inline module containing
  items
- **THEN** the complete declaration and its descendants disappear together and the surrounding items survive

#### Scenario: Remove a field with a separator

- **WHEN** a reader deletes the middle field from `struct Point { x: i32, y: i32, z: i32 }`
- **THEN** the resulting struct contains the original first and last fields in order, separated by one comma

#### Scenario: Remove the sole where predicate

- **WHEN** a reader deletes the only predicate from a written function `where` clause
- **THEN** the `where` node survives as an empty clause and any trailing predicate comma disappears
- **AND** any ordinary comment between the keyword and predicate keeps its original bytes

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
- **THEN** preview requests the new field's `system.root.name` followed by `rust.field.declared-type`
- **WHEN** the parent is a tuple struct or tuple variant
- **THEN** the format supplies the field's name and preview requests only `rust.field.declared-type`
- **AND** an omitted type prevents completion. Invalid types, unexpected bindings and duplicate field names leave source
  unchanged

#### Scenario: Initialize a union and its first field

- **WHEN** a caller selects `rust.union` on an eligible parent
- **THEN** preview requests `system.root.name` on the union, and `system.root.name` and `rust.field.declared-type` on
  its first field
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
| Function, module, struct, union, enum, trait, named field, static, const, type, variant, named generic, macro, single-identifier input | system.root.name |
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

### Requirement: Expose Rust documentation text as node content

The Rust component SHALL supply a documentation comment’s text as `system.node.content`. A written function body SHALL
supply the code between its braces on its own `system.node.content` property. A bodyless signature SHALL supply no body
text. The Rust component SHALL expose types such as `rust.fn` and `rust.file` as structural types and `rust.vis-item` as
a mixin.

#### Scenario: Read a documented function

- **WHEN** a function starts with `/// Reads the gauge.`
- **THEN** its documentation comment shows `Reads the gauge.` as content and the function shows its whole Source passage

#### Scenario: Read a function body

- **WHEN** the reader inspects the body of `fn double(n: u64) -> u64 { n * 2 }`
- **THEN** its `content` is `n * 2`

#### Scenario: Read a parameter declaration

- **WHEN** the reader opens the properties of `crests` in `fn observe(&self, mut crests: [Centimetres; 3])`
- **THEN** the content row shows `mut crests: [Centimetres; 3]` and the receiver’s content is `&self`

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

### Requirement: Declare Rust semantic rename

The Rust format package SHALL declare `rust-analyzer` as its default server and `rust.rename` as its semantic rename
action. The base of `rust.rename` SHALL be `lsp.rename`, whose base SHALL be `system.action`. The command SHALL inherit
its identifier target and required string argument `new-name` from `lsp.rename`. The package SHALL grant rename on named
declarations and provide the identifier range in the selected source revision. Existing structural name edits SHALL keep
their local behavior.

#### Scenario: Inspect the rename declaration

- **WHEN** a reader inspects Rust rename in Commands
- **THEN** `system.action.granted-by` shows the granting node types and `system.action.arguments` lists `new-name`
- **AND** the `new-name` argument declares the required string supplied at invocation and appears once under `arguments`

#### Scenario: Select a method with attributes

- **WHEN** a reader selects a granted method whose declaration starts with a documentation comment, an attribute and
  `pub fn`
- **THEN** semantic rename targets the method identifier in that revision, even if its name also occurs in the comment
- **AND** the request carries the new name supplied by the caller

#### Scenario: Rename a module or another named declaration

- **WHEN** the selected node is a module, function, trait, struct, union, enum, variant, field, type alias, constant,
  static, macro, named generic or named parameter
- **THEN** the Rust plugin grants rename when the node exposes a single editable identifier
- **AND** an unnamed node or receiver supplies no rename target

#### Scenario: Preserve the other name in record shorthand

- **WHEN** a field and a local binding share a shorthand occurrence such as `Gauge { value }`
- **THEN** renaming the field to `reading` previews `Gauge { reading: value }`
- **AND** renaming the binding to `reading` instead previews `Gauge { value: reading }`

#### Scenario: Preserve the parameter binding after a rename

- **WHEN** a proposed name would bind an edited use to another local, or a local macro may capture a parameter that the
  server omitted
- **THEN** Ardent rejects the rename before approval and preserves the original binding

#### Scenario: Equivalent spellings in a trait and its implementation

- **WHEN** a trait declares `r#tick` and an implementation declares `tick`
- **THEN** the reader can rename the method and review its resolved callers from either declaration

#### Scenario: Browse Rust without a server

- **WHEN** the server is disabled or unavailable
- **THEN** the Rust outline still opens and a permitted structural property edit can still change the declaration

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
