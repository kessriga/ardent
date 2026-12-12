## MODIFIED Requirements

### Requirement: Structure nodes

A structure file SHALL list the source scan’s nodes under `nodes`, in document order, root first. Each node SHALL have
`path`, `label`, `kind`, `base`, `range`, and `fingerprint`. The immutable `base` names the format tag for that node.
The label SHALL contain the unescaped display text, including a position for repeated siblings. The file node SHALL
display the source path. The root node SHALL have the kind `file` and the range of the whole file.

#### Scenario: A repeated name equals the node kind

- **WHEN** a set of siblings shares a display label and its first member's original label equals its kind
- **THEN** the first member's structure entry records `named-sibling: true` if any sibling in that set supplies the name
  from a label or a tag declaration, and `false` if all use the generic fallback
- **AND** other structure entries omit the field

#### Scenario: Markdown example

- **WHEN** a format plugin with the Markdown example query of decision-3 scans `docs/spec.md` with this content:

```markdown
Ardent derives an outline from each source file.

## Sync rules

Every command starts with a sync.

### Renames

A rename keeps the fingerprint.
It also keeps every link.

## Example

A short example.
```

- **THEN** `.ardent/cache/files/docs/spec.md/structure.yaml` contains, with example values for `mtime` and
  `format_hash`:

```yaml
schema: 1
stamp:
  size: 201
  mtime: 2026-11-20T08:15:42.123456789Z
  hash: 3818c7c62f776addba39b4a76689ed32986e9e765a465f05d2131650b1c92203
  format: markdown
  format_version: 0.1.0
  format_hash: f44946daaae00ba28ceea81715b037f6b691458a901d5ac95a012af336cc5831
nodes:
  - path: docs/spec.md
    label: docs/spec.md
    kind: file
    base: markdown.file
    range: 0..201
    fingerprint: 64d285e69608de32
  - path: docs/spec.md#paragraph.1
    label: paragraph
    kind: paragraph
    base: markdown.paragraph
    range: 0..49
    fingerprint: 986a9a5665640a09
  - path: docs/spec.md#Sync rules
    label: Sync rules
    kind: heading
    base: markdown.heading
    range: 50..172
    fingerprint: 6afe874c4163626f
  - path: docs/spec.md#Sync rules/paragraph.1
    label: paragraph
    kind: paragraph
    base: markdown.paragraph
    range: 65..99
    fingerprint: c066d35079ec2897
  - path: docs/spec.md#Sync rules/Renames
    label: Renames
    kind: heading
    base: markdown.heading
    range: 100..172
    fingerprint: f2009c466ed1d13a
  - path: docs/spec.md#Sync rules/Renames/paragraph.1
    label: paragraph
    kind: paragraph
    base: markdown.paragraph
    range: 113..171
    fingerprint: 0b019916628c0b2b
  - path: docs/spec.md#Example
    label: Example
    kind: heading
    base: markdown.heading
    range: 172..201
    fingerprint: 5547ffff36732ee1
  - path: docs/spec.md#Example/paragraph.1
    label: paragraph
    kind: paragraph
    base: markdown.paragraph
    range: 184..201
    fingerprint: 7b8f8a6fa531fab0
```

#### Scenario: Rust example

- **WHEN** the packaged Rust format plugin scans `src/engine.rs` with this content:

```rust
pub struct Engine {
    files: Vec<String>,
}

impl Engine {
    pub fn run(&self) -> usize {
        self.files.len()
    }

    fn reset(&mut self) {
        self.files.clear();
    }
}
```

- **THEN** `.ardent/cache/files/src/engine.rs/structure.yaml` contains the following structure (the timestamp is
  illustrative):

```yaml
schema: 1
stamp:
  size: 188
  mtime: 2026-11-20T08:15:42.123456789Z
  hash: bc0644bb4c4483bf81dfa058498edb35826be58d2bd29f040f0607b59aee46a0
  format: rust
  format_version: 0.1.0
  format_hash: 5b8cbdb1127e248a909f9f1a1c9fe8a40821505a67d6ba8356f6f9a0d44260ef
nodes:
  - path: src/engine.rs
    label: src/engine.rs
    kind: file
    base: rust.file
    range: 0..188
    fingerprint: 174add0298423e83
  - path: src/engine.rs#struct Engine
    label: struct Engine
    kind: struct
    base: rust.struct
    range: 0..45
    fingerprint: 7da00149c93556a9
  - path: src/engine.rs#struct Engine/files
    label: files
    kind: field
    base: rust.field
    range: 24..42
    fingerprint: 38ab4f7b1d1050e4
  - path: src/engine.rs#impl Engine
    label: impl Engine
    kind: impl
    base: rust.inherent-impl
    range: 47..187
    fingerprint: e756306dadb3fb00
  - path: src/engine.rs#impl Engine/fn run
    label: fn run
    kind: fn
    base: rust.fn
    range: 65..124
    fingerprint: a33b27c3382d2785
  - path: src/engine.rs#impl Engine/fn run/generic-params
    label: generic-params
    kind: generic-params
    base: rust.generic-params
    range: 75..75
    fingerprint: af1349b9f5f9a1a6
  - path: src/engine.rs#impl Engine/fn run/params
    label: params
    kind: params
    base: rust.params
    range: 75..82
    fingerprint: 9d0ec9efa983c213
  - path: src/engine.rs#impl Engine/fn run/params/self
    label: self
    kind: parameter
    base: rust.receiver
    range: 76..81
    fingerprint: bbc6cff39d3a4de6
  - path: src/engine.rs#impl Engine/fn run/where
    label: where
    kind: where
    base: rust.where
    range: 91..91
    fingerprint: af1349b9f5f9a1a6
  - path: src/engine.rs#impl Engine/fn run/body
    label: body
    kind: body
    base: rust.body
    range: 92..124
    fingerprint: 987ed036e1b76613
  - path: src/engine.rs#impl Engine/fn reset
    label: fn reset
    kind: fn
    base: rust.fn
    range: 130..185
    fingerprint: 0c3892e426b726a6
  - path: src/engine.rs#impl Engine/fn reset/generic-params
    label: generic-params
    kind: generic-params
    base: rust.generic-params
    range: 138..138
    fingerprint: af1349b9f5f9a1a6
  - path: src/engine.rs#impl Engine/fn reset/params
    label: params
    kind: params
    base: rust.params
    range: 138..149
    fingerprint: 2f9c18545a0d2fe5
  - path: src/engine.rs#impl Engine/fn reset/params/self
    label: self
    kind: parameter
    base: rust.receiver
    range: 139..148
    fingerprint: 15df0aa17af27a7f
  - path: src/engine.rs#impl Engine/fn reset/where
    label: where
    kind: where
    base: rust.where
    range: 149..149
    fingerprint: af1349b9f5f9a1a6
  - path: src/engine.rs#impl Engine/fn reset/body
    label: body
    kind: body
    base: rust.body
    range: 150..185
    fingerprint: cb3dc2716547454b
```

- **AND** the direct named children of each function, in order, are `generic-params`, `params`, `where`, and `body`
- **AND** `src/engine.rs#impl Engine/fn run/params/self` previews `&self`, and the Rust plugin reports
  `return-type: usize` on `src/engine.rs#impl Engine/fn run`

### Requirement: Custom tag declarations and stored values

A project tag definition SHALL accept a `base` tag ID, an optional six-digit `#RRGGBB` color and named, typed members.
Omitting `base` SHALL select `system.tag`. It MAY list contributing prototypes in `tags`. Entries SHALL store tag IDs in
`fields.tags` and values under declaration-qualified keys in `fields`. Ardent SHALL validate references and value types
and preserve invalid data for correction.

#### Scenario: Declare a member

- **WHEN** a project declares a member
- **THEN** it accepts the type alone or a mapping with `type`, optional `description` and optional `allowed-values`
  containing literals of that type
- **AND** the optional Boolean fields `inline` and `required` default to false and `show-when-empty` defaults to true

#### Scenario: Store a reference to a tag

- **WHEN** a project member declares `type: tag`
- **THEN** its value is a tag ID from the resolved catalog of built-in, project, format plugin and view plugin tags
- **AND** an explicit `allowed-values` list restricts that choice to the listed tags
- **AND** an attempt to write an unknown or disallowed tag fails and preserves the stored value

#### Scenario: Distinguish two stored priorities

- **WHEN** an anchored entry has `tags: [urgent, review]`, `issue.priority: 3` and `review.priority: 1` under `fields`,
  and both declarations specify integers
- **THEN** the browser reads both values for that node and saving review priority 2 changes only `review.priority`
- **AND** an unknown tag or a text value for an integer field produces a diagnostic naming the file and offending key or
  tag

#### Scenario: Read existing declarations and write descriptions

- **WHEN** a project uses the `visible` member key
- **THEN** Ardent reads it as `inline`
- **AND** tag and member descriptions live with their declarations, while an authored node description lives in its
  per-source entry as `system.root.description`

#### Scenario: An obsolete base key is present

- **WHEN** a project tag definition contains `type`
- **THEN** the configuration reports an invalid field and leaves the authored YAML intact

#### Scenario: Read a required member with fixed options

- **WHEN** a tag declares `state: {type: string, required: true, allowed-values: [todo, done]}`
- **THEN** a new node carrying that tag requires one of those two strings, and the declaration can be inspected on older
  nodes without rewriting their stored fields

#### Scenario: Round-trip an explicit type beside an older declaration

- **GIVEN** project configuration declares `issue` without `base`
- **WHEN** a reader creates `bug` with base `#issue`, syncs and reopens the project
- **THEN** the definition of `bug` records `base: issue`, its inspector shows `#issue`, and the older declaration still
  resolves to `#system.tag`
- **AND** omitting a color permits the ordinary uncolored presentation

#### Scenario: Store a copy of a built-in declaration

- **WHEN** a reader copies a property with a host type onto a tag or node, including Color, Type, NodePath, Property or
  Dyn
- **THEN** the stored member retains the declared type and settings after reopening
- **AND** copying a declaration copies its metadata. Its local values use the ordinary member writer.

### Requirement: Store configured integer value types in schema 1

An Integer declaration MAY store a mapping under `type` with an `integer` key and optional integer `min` and `max`
settings. A List of Integer MAY store the same item descriptor under `list`. Ardent SHALL write an unbounded type as
`integer` or `list<integer>` and preserve existing scalar and sequence values.

#### Scenario: Reopen a configured list declaration

- **GIVEN** a declaration has `type: {list: {integer: {min: 1, max: 5}}}`
- **WHEN** the reader clears max and reopens the project
- **THEN** the item type retains min 1 and has no upper bound
- **WHEN** the reader clears min too
- **THEN** the saved value type is `list<integer>`

### Requirement: Store the target tag on a reference type

A reference restriction SHALL be stored on the reference type descriptor. It SHALL apply to each item of a list of
references. An unrestricted reference or list MAY use its existing type name.

#### Scenario: Round-trip a restricted reference

- **WHEN** the reader saves a reference type with the target tag `review`
- **THEN** the property stores `type: {reference: {target-tag: review}}`
- **AND** a list stores `type: {list: {reference: {target-tag: review}}}`
- **AND** previously saved declarations with `target-tag` alongside `type` retain the same restriction when read

### Requirement: Encode a plugin property as a qualified type and a text value

A schema-1 property declaration SHALL accept `type: <plugin>.<type>`. A stored plugin value SHALL use the text that its
provider validates. The property declaration SHALL supply the type on reopen. A date-only `datetime.DateTime` SHALL use
one `YYYY-MM-DD` string. An unset deadline SHALL have no stored field.

#### Scenario: Read a scalar as a composite

- **WHEN** a declaration specifies `type: datetime.DateTime` and the supplying view entry has `deadline: "2028-02-29"`
  under `fields`
- **THEN** the reopened property has date `2028-02-29` and time unset
- **AND** the view file retains its original bytes

## ADDED Requirements

### Requirement: Separate bases from value types

Tag and command declarations SHALL use `base` for direct inheritance. Member declarations SHALL use `type` for their
value type. Ardent SHALL reject obsolete keys without rewriting the file.

#### Scenario: Declare a date on a derived tag

- **WHEN** a project defines `issue` and `bug: {base: issue, properties: {due: {type: datetime.DateTime}}}`
- **THEN** reopening the project preserves the base and property type without storing a second base on `due`
