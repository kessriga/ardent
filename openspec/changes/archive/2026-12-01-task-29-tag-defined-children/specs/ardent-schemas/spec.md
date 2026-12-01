# Project declarations and Rust structure

## MODIFIED Requirements

### Requirement: Structure nodes

A structure file SHALL list the source scan’s nodes under `nodes`, in document order, root first. Each node SHALL have
`path`, `label`, `kind`, `type`, `range`, and `fingerprint`. The immutable `type` names the format tag for that node.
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
schema: 3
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
    type: markdown.file
    range: 0..201
    fingerprint: 64d285e69608de32
  - path: docs/spec.md#paragraph.1
    label: paragraph
    kind: paragraph
    type: markdown.paragraph
    range: 0..49
    fingerprint: 986a9a5665640a09
  - path: docs/spec.md#Sync rules
    label: Sync rules
    kind: heading
    type: markdown.heading
    range: 50..172
    fingerprint: 6afe874c4163626f
  - path: docs/spec.md#Sync rules/paragraph.1
    label: paragraph
    kind: paragraph
    type: markdown.paragraph
    range: 65..99
    fingerprint: c066d35079ec2897
  - path: docs/spec.md#Sync rules/Renames
    label: Renames
    kind: heading
    type: markdown.heading
    range: 100..172
    fingerprint: f2009c466ed1d13a
  - path: docs/spec.md#Sync rules/Renames/paragraph.1
    label: paragraph
    kind: paragraph
    type: markdown.paragraph
    range: 113..171
    fingerprint: 0b019916628c0b2b
  - path: docs/spec.md#Example
    label: Example
    kind: heading
    type: markdown.heading
    range: 172..201
    fingerprint: 5547ffff36732ee1
  - path: docs/spec.md#Example/paragraph.1
    label: paragraph
    kind: paragraph
    type: markdown.paragraph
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
schema: 3
stamp:
  size: 188
  mtime: 2026-11-20T08:15:42.123456789Z
  hash: bc0644bb4c4483bf81dfa058498edb35826be58d2bd29f040f0607b59aee46a0
  format: rust
  format_version: 0.1.0
  format_hash: feae036ed23248b999bdb87cfa9a64920ae906a49a47dd686e03e102913493e4
nodes:
  - path: src/engine.rs
    label: src/engine.rs
    kind: file
    type: rust.file
    range: 0..188
    fingerprint: 174add0298423e83
  - path: src/engine.rs#struct Engine
    label: struct Engine
    kind: struct
    type: rust.struct
    range: 0..45
    fingerprint: 7da00149c93556a9
  - path: src/engine.rs#struct Engine/files
    label: files
    kind: field
    type: rust.field
    range: 24..42
    fingerprint: 38ab4f7b1d1050e4
  - path: src/engine.rs#impl Engine
    label: impl Engine
    kind: impl
    type: rust.impl
    range: 47..187
    fingerprint: e756306dadb3fb00
  - path: src/engine.rs#impl Engine/fn run
    label: fn run
    kind: fn
    type: rust.fn
    range: 65..124
    fingerprint: a33b27c3382d2785
  - path: src/engine.rs#impl Engine/fn run/generic-params
    label: generic-params
    kind: generic-params
    type: rust.generic-params
    range: 75..75
    fingerprint: af1349b9f5f9a1a6
  - path: src/engine.rs#impl Engine/fn run/params
    label: params
    kind: params
    type: rust.params
    range: 75..82
    fingerprint: 9d0ec9efa983c213
  - path: src/engine.rs#impl Engine/fn run/params/self
    label: self
    kind: parameter
    type: rust.parameter
    range: 76..81
    fingerprint: bbc6cff39d3a4de6
  - path: src/engine.rs#impl Engine/fn run/return
    label: return
    kind: return
    type: rust.return
    range: 83..91
    fingerprint: c97e6f25010f9074
  - path: src/engine.rs#impl Engine/fn run/where
    label: where
    kind: where
    type: rust.where
    range: 91..91
    fingerprint: af1349b9f5f9a1a6
  - path: src/engine.rs#impl Engine/fn run/body
    label: body
    kind: body
    type: rust.body
    range: 92..124
    fingerprint: 987ed036e1b76613
  - path: src/engine.rs#impl Engine/fn reset
    label: fn reset
    kind: fn
    type: rust.fn
    range: 130..185
    fingerprint: 0c3892e426b726a6
  - path: src/engine.rs#impl Engine/fn reset/generic-params
    label: generic-params
    kind: generic-params
    type: rust.generic-params
    range: 138..138
    fingerprint: af1349b9f5f9a1a6
  - path: src/engine.rs#impl Engine/fn reset/params
    label: params
    kind: params
    type: rust.params
    range: 138..149
    fingerprint: 2f9c18545a0d2fe5
  - path: src/engine.rs#impl Engine/fn reset/params/self
    label: self
    kind: parameter
    type: rust.parameter
    range: 139..148
    fingerprint: 15df0aa17af27a7f
  - path: src/engine.rs#impl Engine/fn reset/return
    label: return
    kind: return
    type: rust.return
    range: 149..149
    fingerprint: af1349b9f5f9a1a6
  - path: src/engine.rs#impl Engine/fn reset/where
    label: where
    kind: where
    type: rust.where
    range: 149..149
    fingerprint: af1349b9f5f9a1a6
  - path: src/engine.rs#impl Engine/fn reset/body
    label: body
    kind: body
    type: rust.body
    range: 150..185
    fingerprint: cb3dc2716547454b
```

- **AND** the direct named children of each function, in order, are `generic-params`, `params`, `return`, `where`, and
  `body`
- **AND** `src/engine.rs#impl Engine/fn run/params/self` previews `&self`, and `src/engine.rs#impl Engine/fn run/return`
  previews `-> usize`

## ADDED Requirements

### Requirement: Store tag child declarations and extension permissions

Project `tag-definitions` SHALL accept an ordered `children` list of nonblank direct names and two optional Boolean
fields, `allow-custom-children` and `allow-custom-properties`. Both default to true for project definitions. Project
`tag-extensions` SHALL accept additions under an existing tag ID, checked against that tag’s permissions. An extension
SHALL preserve the owner’s identity, base list, permissions and existing declarations.

#### Scenario: Assign an authored tag with a required child

- **WHEN** project config contains the following definition and an anchored `@tags.yaml` entry for a Rust function
  contains `fields: {tags: [review], review.reviewer: Ada}`

```yaml
tag-definitions:
  review:
    base: [tag]
    color: "#4477aa"
    children: [review]
    properties:
      reviewer: string
```

- **THEN** reopening the project after a cache rebuild restores the same child and reviewer value
- **AND** the config and entry suffice to reconstruct the empty child

#### Scenario: Extend a tag through project config

- **WHEN** `tag-extensions` contains `review: {children: [approval]}` and the definition permits custom children
- **THEN** each node carrying `review` also has an `approval` child

#### Scenario: Diagnose invalid additions

- **WHEN** an extension names an unknown tag, attempts to replace an owned declaration, supplies a non-Boolean
  permission in a definition, or adds a member that its owner forbids
- **THEN** sync identifies the invalid field and tag, preserves the authored YAML and leaves the invalid addition
  unapplied
