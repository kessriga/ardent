# ardent-schemas Specification

## Purpose

Defines the YAML schema of each kind of file in `.ardent/`: the schema version, the rules that every file follows, the
fingerprint, structure files, view files, derived view files, and the backlink index. The schemas follow decision-4 and
use the node paths, links, and statuses of decision-1.

## Requirements

### Requirement: Schema version

Every YAML file that Ardent reads or writes in `.ardent/` SHALL start with the key `schema`, whose value is an integer.
Ardent 0.0.0 SHALL write schema 1 for every kind of file. The `schema` of `config.yaml` SHALL also version the layout of
`.ardent/`.

#### Scenario: New view file

- **WHEN** Ardent writes a new view file
- **THEN** its first line is `schema: 1`

### Requirement: Unknown schema in user data

When `config.yaml`, a plugin manifest, or a view file has no `schema` or a version that Ardent does not know, Ardent
SHALL report the file and SHALL NOT change it. For `config.yaml` or a manifest, the command SHALL fail. For a view file,
the sync SHALL go on with the other files.

#### Scenario: View file from a newer Ardent

- **WHEN** `.ardent/views/src/engine.rs/comments.yaml` has `schema: 99`, and the reader syncs
- **THEN** the sync reports the file and its version
- **AND** the file keeps its content byte for byte

#### Scenario: Configuration without a version

- **WHEN** `.ardent/config.yaml` has no `schema` key
- **THEN** every Ardent command fails with a message that names the file

### Requirement: Unknown schema in the cache

When a file in `.ardent/cache/` has no `schema` or a version that Ardent does not know, Ardent SHALL delete the file and
build it again.

#### Scenario: Structure file from another version

- **WHEN** `.ardent/cache/files/src/engine.rs/structure.yaml` has `schema: 7`
- **THEN** the next sync scans `src/engine.rs` and writes a structure file with `schema: 1`

### Requirement: Key style and order

Ardent SHALL write block-style YAML with snake_case keys, in the order that this spec lists them for each kind of file.

#### Scenario: Order of entry keys

- **WHEN** Ardent writes a stored entry that has every key
- **THEN** the keys come in the order `id`, `created`, `anchor`, `fields`, `refs`

### Requirement: Ranges

Ardent SHALL write each byte range and line range as a string `start..end`, where `start` is included and `end` is not.

#### Scenario: Byte range of a function

- **WHEN** a function starts at byte 65 and its last byte is byte 123
- **THEN** its structure node has `range: 65..124`

### Requirement: Full node paths

Every node path in every file in `.ardent/` SHALL be a full node path, as the outline spec and decisions 1 and 10 define
it: the source path, `#`, and the labels from the root.

#### Scenario: One search finds every use

- **WHEN** a person searches `.ardent/` for `src/engine.rs#impl Engine/fn run`
- **THEN** the search finds the structure node, each derived entry for the node, and each stored link to the node

### Requirement: Store a typed default on a property declaration

A detailed property declaration in schema 1 project configuration or a node-local view SHALL accept an optional
`default` key using the property's value encoding. Omitting the key SHALL leave the choice to the type. Ardent SHALL
validate explicit defaults on load and before saving a declaration, including changes to its constraints. Invalid input
SHALL identify the property and leave authored files intact.

#### Scenario: Reopen a property with a default

- **WHEN** a reader saves `priority: {type: integer, default: 5}` on a project tag or directly on a node and reopens
- **THEN** the declaration retains 5 without adding a priority value to any instance
- **AND** opening an older declaration with no `default` leaves its spelling and saved values intact

#### Scenario: Reject a conflicting declaration

- **GIVEN** a priority permits 1 through 10 and has an explicit default of 5
- **WHEN** the reader tries to save a default of 20 or restricts the allowed values to 1 and 2
- **THEN** Ardent names the priority and the failed constraint and preserves the previous declaration and values

#### Scenario: Validate a plugin default on a property

- **WHEN** a reader declares `due: {type: datetime.DateTime, default: "2028-02-29"}`
- **THEN** the declaration retains the provider's canonical text and the intrinsic default remains absent
- **WHEN** the reader changes the default to `2027-02-29` or the provider cannot validate it
- **THEN** the save fails without changing the prior declaration

#### Scenario: Follow a reference in a declaration

- **GIVEN** a Reference default names an eligible node and a fixed String default contains the same marker
- **WHEN** the target moves and sync resolves its new node path
- **THEN** the Reference default follows the same target as a fixed Reference choice and the String remains literal
- **AND** a new default naming a missing or ineligible target fails validation

### Requirement: Preserve explicit values and absence through sync

Ardent SHALL distinguish a missing field, a locally cleared field and a field containing `false`, `0`, `""` or `[]`. It
SHALL preserve those distinctions across sync, cache rebuild and reopen. The same four values SHALL survive as explicit
declaration defaults even when equal to their intrinsic defaults.

#### Scenario: Compare two nodes with the same optional properties

- **GIVEN** one node has no values and another explicitly stores `false`, `0`, `""` and `[]` in matching properties
- **WHEN** the reader syncs and reopens the project
- **THEN** the first node still lacks those fields and the second retains all four typed values
- **AND** neither node acquires local absence markers for those fields

#### Scenario: Clear an inherited value locally

- **WHEN** a reader clears an inherited priority and reopens after a cache rebuild
- **THEN** the node's `owned-empty` contains the qualified priority key and its `fields` omits that key
- **WHEN** the reader saves zero on that node and syncs
- **THEN** `fields` contains the integer zero and `owned-empty` no longer contains that key

#### Scenario: Preserve an explicit empty default

- **WHEN** a declaration with `default: []` survives a save and reopen
- **THEN** the declaration still contains the empty sequence and an unset instance has no list field

### Requirement: Optional keys

Ardent SHALL leave out an optional key that has no value and omit empty lists unless the list represents an explicit
property value or declaration default. It SHALL retain an explicit empty list in either position.

#### Scenario: Entry without references

- **WHEN** an entry's text values contain no reference
- **THEN** the entry has no `refs` key

#### Scenario: An empty list is a saved value

- **WHEN** a reader saves an empty list in `review.labels` on an entry with no references
- **THEN** the entry stores `review.labels: []` in `fields` and omits `refs`

### Requirement: Unknown keys

Ardent SHALL reject a key that this spec does not define, except inside `fields`. It SHALL report the file and the key,
and handle the file as a file with an unknown schema.

#### Scenario: Typo in an anchor

- **WHEN** an agent writes `anchr:` in place of `anchor:` in a view file
- **THEN** the sync reports the file and the key `anchr`
- **AND** the file keeps its content byte for byte

### Requirement: Fingerprint

A fingerprint SHALL be the BLAKE3 hash of the node's normalized text, cut to its first 8 bytes, as 16 lowercase hex
digits. To normalize, Ardent SHALL take the bytes of the node's range, remove its label ranges, replace each run of
ASCII whitespace (bytes 0x09 to 0x0D and 0x20) with one space, and remove a space at the start or the end. The root node
SHALL use the whole file and no label ranges.

#### Scenario: Function in the Rust example

- **WHEN** Ardent computes the fingerprint of `src/engine.rs#impl Engine/fn run` in the Rust example, whose label ranges
  are `69..71` (`fn`) and `72..75` (`run`)
- **THEN** the normalized text is `pub (&self) -> usize { self.files.len() }`
- **AND** the fingerprint is `a33b27c3382d2785`

#### Scenario: Line endings

- **WHEN** a checkout has CRLF line endings in `src/engine.rs` in place of LF
- **THEN** every node of `src/engine.rs` has the same fingerprint as in the LF checkout

#### Scenario: Rename

- **WHEN** a person renames `fn run` to `fn start` and changes nothing else
- **THEN** the fingerprint of the renamed node is still `a33b27c3382d2785`

### Requirement: Stamp

A structure file SHALL have a `stamp` with these keys: `size` in bytes; `mtime`, the modification time as an RFC 3339
UTC timestamp at the precision the file system gives; `hash`, the full BLAKE3 hash of the file as 64 lowercase hex
digits; and `format`, `format_version`, and `format_hash` of the format plugin.

#### Scenario: Stamp of the Rust example

- **WHEN** a sync scans the 188 bytes of the Rust example
- **THEN** the stamp has `size: 188` and `hash: bc0644bb4c4483bf81dfa058498edb35826be58d2bd29f040f0607b59aee46a0`

### Requirement: Format hash

For every format plugin, `format_hash` SHALL be the BLAKE3 hash of the complete `format.wasm` file, as 64 lowercase hex
digits.

#### Scenario: Changed query

- **WHEN** a person installs a rebuilt `.ardent/plugins/html/format.wasm` with a changed query and the same manifest
  version
- **THEN** the next sync finds a different `format_hash` and scans every tracked HTML file again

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

### Requirement: View file

A view file SHALL hold `schema` and `entries`, a list of stored entries. Each entry SHALL have `id`, `created`,
`anchor`, and `fields`, and SHALL have `refs` when its text values contain references. Ardent SHALL write `id`,
`created`, `anchor`, and `refs`; the view plugin SHALL own `fields`.

#### Scenario: Rust example

- **WHEN** a person comments on `fn run` of the Rust example, and `fn reset` was named `fn clear` before the last sync
- **THEN** `.ardent/views/src/engine.rs/comments.yaml` contains:

```yaml
schema: 1
entries:
  - id: 4k2m9qx7tb
    created: 2026-11-20T08:20:00Z
    anchor:
      path: src/engine.rs#impl Engine/fn run
      fingerprint: a33b27c3382d2785
      status: confirmed
    fields:
      text: This function contradicts @[docs/spec.md#Sync rules]. See also @[src/engine.rs#impl Engine/fn reset].
      resolved: false
    refs:
      - path: docs/spec.md#Sync rules
        fingerprint: 6afe874c4163626f
        status: confirmed
      - path: src/engine.rs#impl Engine/fn reset
        fingerprint: 0c3892e426b726a6
        status: unconfirmed
        was: src/engine.rs#impl Engine/fn clear
```

#### Scenario: Markdown example

- **WHEN** a person comments on one line of `Renames` in the Markdown example, and an older comment points at a
  `Glossary` section that no longer exists
- **THEN** `.ardent/views/docs/spec.md/comments.yaml` contains:

```yaml
schema: 1
entries:
  - id: 0f6yq3ncs1
    created: 2026-11-20T08:16:00Z
    anchor:
      path: docs/spec.md#Sync rules/Renames
      fingerprint: f2009c466ed1d13a
      status: confirmed
      quote: It also keeps every link.
      lines: 3..4
    fields:
      text: Only links in stored views. The code is in @[src/engine.rs#impl Engine/fn run].
      resolved: false
    refs:
      - path: src/engine.rs#impl Engine/fn run
        fingerprint: a33b27c3382d2785
        status: confirmed
  - id: m3tz8e5kdp
    created: 2026-11-20T08:10:00Z
    anchor:
      path: docs/spec.md#Glossary
      fingerprint: 1c0d7e6a9b2f4053
      status: orphan
    fields:
      text: Define the stamp here.
      tags:
        - glossary
        - todo
```

### Requirement: Stored view entry creation time

When Ardent creates a stored view entry, it SHALL write the current host time in `created` as an RFC 3339 UTC timestamp
with a `Z` suffix. When sync first sees an otherwise valid stored entry without `created`, it SHALL fill in the current
host time. Ardent SHALL preserve a valid `created` across edits, syncs, ID repairs and moves between view files. For a
malformed `created`, it SHALL report the affected file and key, preserve the file and continue with other files.

#### Scenario: Entry written outside Ardent

- **WHEN** a sync at `2026-11-20T08:20:00Z` first sees a valid comment without an ID or creation time
- **THEN** it writes a new ID and `created: 2026-11-20T08:20:00Z` and places the entry in ID order

#### Scenario: Comment follows its node

- **WHEN** sync moves a comment to another view file after its node moves to another source file
- **THEN** the comment keeps its original creation time

#### Scenario: Invalid time

- **WHEN** an external writer gives an entry `created: yesterday`
- **THEN** sync reports its view file and `created`, preserves the file byte for byte and continues with other files

### Requirement: Fields

`fields` SHALL be a mapping from field name to value. A YAML string SHALL be a text, a YAML number a number, a YAML
boolean a flag, and a list of YAML strings a list of texts. Ardent SHALL keep the fields in the order that the view
plugin returns them.

#### Scenario: Field types in the Markdown example

- **WHEN** Ardent reads the entry `m3tz8e5kdp` of the Markdown example
- **THEN** it passes `text` to the view plugin as a text and `tags` as a list of two texts

### Requirement: Anchor

An anchor SHALL have `path`, `fingerprint`, and `status`. It SHALL have `was` only when its status is `unconfirmed`. It
MAY narrow to part of the node with `quote` and `lines`, where `lines` holds line offsets from the first line of the
node. It SHALL have `lines` only together with `quote`.

#### Scenario: Quote in the Markdown example

- **WHEN** Ardent resolves the anchor of entry `0f6yq3ncs1` in the Markdown example
- **THEN** it finds `It also keeps every link.` on line offset 3 of `docs/spec.md#Sync rules/Renames`

#### Scenario: Confirmation

- **WHEN** a person confirms the reference to `src/engine.rs#impl Engine/fn reset` in the Rust example
- **THEN** its status becomes `confirmed` and its `was` key disappears

### Requirement: References list

`refs` SHALL have one item for each distinct node path in the entry's text values, in the order of first appearance:
fields in their order, and the texts of a list in their order. Each item SHALL have `path`, `fingerprint`, and `status`,
and `was` under the same rule as an anchor.

#### Scenario: Two references

- **WHEN** the text of an entry is `See @[b.md#B], @[a.md#A], and @[b.md#B] again.`
- **THEN** `refs` has two items, first `b.md#B` and then `a.md#A`

### Requirement: Link status

An anchor or `refs` item SHALL have status `confirmed`, `unconfirmed`, `orphan` or `deleted`. An orphan SHALL keep its
last known path and fingerprint for later resolution. After a verified deletion the stored reference SHALL keep its
fingerprint and use status `deleted`. Its path and inline markers SHALL use
`#deleted/<deletion-id>/<former canonical node path>`. Sync SHALL keep it detached from live nodes.

#### Scenario: Orphan in the Markdown example

- **WHEN** no node matches the anchor of entry `m3tz8e5kdp`
- **THEN** its anchor keeps `path: docs/spec.md#Glossary` and `fingerprint: 1c0d7e6a9b2f4053`, with `status: orphan`

#### Scenario: Identify a deletion across files

- **WHEN** references to the same deleted subtree appear in multiple files
- **THEN** each uses the same deletion ID of 32 lowercase hexadecimal digits

#### Scenario: Delete a target before its marker has been synced

- **WHEN** a reader writes a reference to a descendant and deletes its ancestor through Ardent before the next sync
- **THEN** the marker records the deletion and its reference record keeps the descendant's fingerprint from before the
  edit

### Requirement: Entry ID

Each stored entry SHALL have an `id` of 10 random characters from `0123456789abcdefghjkmnpqrstvwxyz` (lowercase
Crockford base32). An ID SHALL be unique in the project.

#### Scenario: New entry

- **WHEN** a person adds a comment
- **THEN** its `id` matches `^[0-9a-hjkmnp-tv-z]{10}$` and no other entry in the project has it

### Requirement: Entry order

Ardent SHALL insert each entry that it creates, moves, or gives an ID before the first entry in the file whose ID sorts
after its own ID, in byte order. Ardent SHALL NOT reorder the existing entries of a file.

#### Scenario: Insert by ID

- **WHEN** a view file holds entries with IDs `0f6yq3ncs1` and `m3tz8e5kdp`, and Ardent adds an entry with ID
  `9xw2m4bt7c`
- **THEN** the new entry is the second entry of the file

#### Scenario: Path rewrite

- **WHEN** a sync rewrites the anchor path of an entry inside the same source file
- **THEN** the entry keeps its place in the file

#### Scenario: Concurrent additions merge

- **WHEN** two git branches each add one entry to the same view file, and the new IDs sort into different places
- **THEN** git merges the two branches without a conflict

### Requirement: Entry without ID

When a view file has an entry without `id`, the next sync SHALL give it a new ID and move it to its place by that ID.

#### Scenario: Entry written by an agent

- **WHEN** an agent appends an entry without `id` at the end of a view file
- **THEN** the next sync gives the entry an ID and moves it to its place by that ID

### Requirement: Duplicate IDs

When two entries have the same ID, the sync SHALL give a new ID to one of them and report the change. It SHALL change
the entry in the view file whose path sorts later, or the later entry when both are in one file. If an invalid plugin
manifest requires sync to preserve one of the files, its entries SHALL keep their IDs. Sync SHALL assign new IDs to
conflicting entries in writable files.

#### Scenario: Same ID after a merge

- **WHEN** `views/docs/spec.md/comments.yaml` and `views/src/engine.rs/comments.yaml` both hold an entry with ID
  `4k2m9qx7tb`
- **THEN** the sync gives a new ID to the entry in `views/src/engine.rs/comments.yaml` and reports both files

### Requirement: Derived view file

A derived view file SHALL hold `schema`, `plugin_version`, `source_hash` (the `hash` of the source file it was computed
from), and `entries`. Each entry SHALL have `node`, a full node path, and `fields`. Ardent SHALL compute the file again
when the plugin version or the source hash differs.

#### Scenario: Complexity of the Rust example

- **WHEN** a `complexity` view plugin, version 0.2.0, computes entries for the Rust example
- **THEN** `.ardent/cache/files/src/engine.rs/complexity.yaml` contains:

```yaml
schema: 1
plugin_version: 0.2.0
source_hash: bc0644bb4c4483bf81dfa058498edb35826be58d2bd29f040f0607b59aee46a0
entries:
  - node: src/engine.rs#impl Engine/fn run
    fields:
      complexity: 1
  - node: src/engine.rs#impl Engine/fn reset
    fields:
      complexity: 1
```

#### Scenario: Plugin upgrade

- **WHEN** the `complexity` plugin changes to version 0.3.0
- **THEN** the next sync computes `complexity.yaml` again for every tracked file

### Requirement: Backlink index

The backlink index SHALL hold `schema`, `view_files`, and `targets`. `view_files` SHALL map the path of each view file,
relative to `.ardent/`, to its `size`, `mtime`, and `hash`. `targets` SHALL map each node path, in byte order, to the
links that point at it: `entry`, `file`, `view`, and `link` (`anchor` or `ref`).

#### Scenario: Index of both examples

- **WHEN** the project holds the Markdown and Rust view files of this spec
- **THEN** `.ardent/cache/backlinks.yaml` contains, with example values for `mtime`:

```yaml
schema: 1
view_files:
  views/docs/spec.md/comments.yaml:
    size: 741
    mtime: 2026-11-20T08:20:11.402913000Z
    hash: 3c7a87b4fa6317512a35c477b49f9b837a915bc310af6465691dda0c5e749fb2
  views/src/engine.rs/comments.yaml:
    size: 612
    mtime: 2026-11-20T08:20:04.118204000Z
    hash: 34b2e2bf78ed427ac276953622d4839ee9a7fc4eaeed3ea8d4c04cae350a3877
targets:
  docs/spec.md#Glossary:
    - entry: m3tz8e5kdp
      file: docs/spec.md
      view: comments
      link: anchor
  docs/spec.md#Sync rules:
    - entry: 4k2m9qx7tb
      file: src/engine.rs
      view: comments
      link: ref
  docs/spec.md#Sync rules/Renames:
    - entry: 0f6yq3ncs1
      file: docs/spec.md
      view: comments
      link: anchor
  src/engine.rs#impl Engine/fn reset:
    - entry: 4k2m9qx7tb
      file: src/engine.rs
      view: comments
      link: ref
  src/engine.rs#impl Engine/fn run:
    - entry: 0f6yq3ncs1
      file: docs/spec.md
      view: comments
      link: ref
    - entry: 4k2m9qx7tb
      file: src/engine.rs
      view: comments
      link: anchor
```

### Requirement: Order of index rows

Within a target, the backlink index SHALL list links in the byte order of their view file paths, then in the order of
the entries in the file, with an anchor before a reference of the same entry.

#### Scenario: Two links to fn run

- **WHEN** an entry in `views/docs/spec.md/comments.yaml` references `fn run`, and an entry in
  `views/src/engine.rs/comments.yaml` is anchored to it
- **THEN** the row from `views/docs/spec.md/comments.yaml` comes first

### Requirement: Stored entries only

The backlink index SHALL cover the links of stored entries only. It SHALL NOT list references in derived entries.

#### Scenario: Reference in a derived entry

- **WHEN** a derived view writes `@[docs/spec.md#Example]` into a text field
- **THEN** the backlink index has no row for that reference

### Requirement: Custom tag declarations and stored values

A project tag definition SHALL accept a `base` tag ID, an optional six-digit `#RRGGBB` color and named, typed members.
Omitting `base` SHALL select `system.tag`. It MAY list contributing prototypes in `tags`. Entries SHALL store tag IDs in
`fields.tags` and values under declaration-qualified keys in `fields`. Ardent SHALL validate references and value types
and preserve invalid data for correction.

#### Scenario: Declare a member

- **WHEN** a project declares a member
- **THEN** it accepts the type alone or a mapping with `type`, optional `description` and optional `allowed-values`
  containing literals of that type
- **AND** the optional Boolean `inline` defaults to false and `show-when-empty` defaults to true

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

- **WHEN** a tag declares `state: {type: string, allowed-values: [todo, done]}` on `issue` with
  `requires: [issue.state]`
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

### Requirement: Store tag child declarations and extension permissions

Project tag definitions SHALL accept an ordered list of nonblank child names and an optional Boolean `final`. Project
tags SHALL default to `final: false`. An extension SHALL preserve the owner’s identity, its contributing tags, its
permissions and its existing declarations. A final definition SHALL reject new properties and children and allow values
for declared properties, including `tags`.

#### Scenario: Assign an authored tag with a required child

- **WHEN** project config contains the following definition and an anchored `@tags.yaml` entry for a Rust function
  contains `fields: {tags: [review], review.reviewer: Ada}`

```yaml
tag-definitions:
  review:
    color: "#4477aa"
    children: [review]
    properties:
      reviewer: string
```

- **THEN** reopening the project after a cache rebuild restores the same child and reviewer value
- **AND** the config and entry suffice to reconstruct the empty child

#### Scenario: Extend a tag through project config

- **WHEN** `tag-extensions` contains `review: {children: [approval]}` and the definition has `final: false`
- **THEN** each node carrying `review` also has an `approval` child

#### Scenario: Read a project with the earlier extension flags

- **WHEN** a project uses the earlier child and property permissions
- **THEN** its definition is final if either permission disallows extension
- **AND** reading the project preserves the authored YAML

#### Scenario: Diagnose invalid additions

- **WHEN** an extension names an unknown tag, replaces an owned declaration, supplies a non-Boolean permission or adds a
  new property or child to a final definition
- **THEN** sync reports the invalid field and tag, preserves the authored YAML and leaves the addition unapplied

### Requirement: Store visibility defaults and values

Project tag definitions and tag extensions MAY supply a Boolean `show-when-empty` default. A stored tag assignment MAY
supply `system.root.show-when-empty` under `fields` for its anchored node. Ardent SHALL validate the property as a
Boolean and preserve authored files when reporting an invalid value. A project MAY set `show-when-empty` on an
individual format property under the declaring tag's `property-overrides`. The override changes presentation even if the
tag forbids custom properties.

#### Scenario: Show empty parameter lists in one project

- **WHEN** a project sets `tag-extensions.rust.params.show-when-empty` to true
- **THEN** functions in that project show their empty parameter list while other Rust parts retain their visibility
  defaults

#### Scenario: Override a plugin property in one project

- **WHEN** `tag-extensions.rust.fn.property-overrides.visibility.show-when-empty` is false
- **THEN** empty `rust.fn.visibility` rows are hidden inline after reopening the project and remain accessible in the
  full viewer
- **AND** the plugin still owns the property, and source values, other properties and action grants are preserved

### Requirement: Declare permitted source actions on project tags

A project tag definition SHALL accept an optional `actions` list. Each create declaration SHALL be a sequence of the
verb `create-node` and one qualified child type. Each workspace declaration SHALL be a sequence of `workspace` and one
qualified plugin action ID. Each invocation supplies its own arguments. An omitted list SHALL contribute no actions. The
anchored `disabled-actions` list on a node MAY disable a granted workspace action by its qualified ID.

#### Scenario: Declare permission without fixing the function name

- **WHEN** a project tag in `tag-definitions` contains `actions: [[create-node, rust.fn]]`
- **THEN** the tag grants permission to request creation of a Rust function wherever the Rust plugin supports it

#### Scenario: Reject an invocation stored as a declaration

- **WHEN** a tag contains `actions: [[create-node, rust.fn, reset]]`
- **THEN** Ardent reports the invalid declaration and its owning tag and preserves the authored YAML

#### Scenario: Disable a granted workspace action on one node

- **WHEN** a node inherits `actions: [[workspace, rust.rename]]` from an owner and stores
  `disabled-actions: [rust.rename]` on its own entry
- **THEN** the node cannot run that action until it is enabled again

### Requirement: Store property defaults for a named child

A project MAY store `child-defaults` in a tag definition or tag extension. Each entry SHALL name a required direct child
of that tag and map qualified writable Ardent property keys to typed scalar values. A format tag that disallows
additional children SHALL allow defaults for its existing children. Ardent SHALL reject unknown children, incompatible
values, and properties owned by source. A default SHALL NOT create a stored view entry for each instance.

#### Scenario: Configure the parameter list on every Rust function

- **WHEN** a project sets `tag-extensions.rust.fn.child-defaults.params.system.root.show-when-empty` to true
- **THEN** Ardent accepts the setting and preserves the Rust source and other tag settings

### Requirement: Store a local deletion restriction

A node's anchored `disabled-actions` list SHALL accept the action key `delete-node`. Re-enabling deletion SHALL clear
only that restriction. Existing entries that omit the key SHALL continue to use the inherited grant and the owning
format's support.

Ardent SHALL treat stored `create TYPE` and `delete` restrictions as `create-node TYPE` and `delete-node` restrictions.
Stored `set-content`, `edit-contents` and `set-contents` restrictions SHALL disable `set-property system.node.content`.

#### Scenario: Reopen a node with two restrictions

- **WHEN** a reader disables deletion and a property action on a node, reopens the project and re-enables deletion
- **THEN** the supported delete action becomes available again and the property action remains disabled

#### Scenario: Honor an existing contents restriction

- **WHEN** a node has a stored `disabled-actions` entry for a retired content verb
- **THEN** discovery omits the content property edit and direct execution rejects it for that node

### Requirement: Declare a required tag application

A tag definition or extension MAY set its `tags` property to an ordered list of tag references. Each reference MAY use a
tag ID or specify a `tag` ID and its Boolean `required` flag. Required applications SHALL contribute their declarations
to instances of the declaring tag. Existing `tag-applications` entries SHALL remain readable.

#### Scenario: Require a tag on one type of node

- **WHEN** the extension on a Rust field declares `tags: [{tag: review, required: true}]`
- **THEN** a field inherits the requirements of `review` and another node type can use the same tag optionally

### Requirement: Record a pending source and tag view creation

Before publishing a creation that adds a tag view entry, Ardent SHALL persist a private versioned record in
`.ardent/.pending-create.yaml`. It SHALL name the relative source file, identify the original and approved revisions of
both files, and contain the exact new entries with their anchors, typed fields, confirmed reference fingerprints, IDs
and creation times. A missing original view SHALL be distinguishable from an existing view. The record SHALL survive
removal of the derived cache.

#### Scenario: Recover with the original entry identity

- **WHEN** a pending creation's source and tag view both match the approved revisions
- **THEN** sync clears the record and preserves each new entry's ID, creation time and typed fields

#### Scenario: Recover a new reference after its target moves

- **WHEN** creation saves the source, stops before writing the tag view, and a referenced node moves before sync
- **THEN** sync uses the fingerprints in the schema 1 creation record to follow the target for each occurrence
- **AND** clearing the cache before recovery preserves the new entry’s identity and the order of its reference items

### Requirement: Identify authored views affected by a pending reorder

Before changing authored data, a reorder SHALL write a private `.ardent/.pending-reorder.yaml` record with the relative
source path, its before and after hashes and file identities, old-to-new node paths, and both hashes of each affected
view or config file. Recovery SHALL survive removal of the derived cache.

#### Scenario: Recover without cached structures

- **WHEN** a process stops after moving positional siblings and the reader clears `.ardent/cache/` before running sync
- **THEN** sync uses the record and matching file revisions to finish the view updates and removes the record after
  successful publication
- **AND** if the source is byte-identical before and after the move, the persisted record identifies the approved
  permutation and records the same file identity for both revisions

#### Scenario: Record the files affected by a reorder

- **WHEN** a reorder changes a tag view, another view or project configuration
- **THEN** the schema 1 record includes the revisions of each affected file

#### Scenario: An external replacement has the intended bytes

- **WHEN** another program replaces the source recorded in a receipt with file identities with a different file
  containing the intended bytes before recovery
- **THEN** sync reports the source conflict and retains the receipt and authored views

#### Scenario: Recover a reorder with distinct source revisions

- **WHEN** the record identifies two different source revisions by content hash
- **THEN** sync uses its recorded content hashes to recover the pending reorder

### Requirement: Store a declaration on its owner

A tag declaration SHALL use the existing project tag definition or extension. A concrete node's `@tags.yaml` entry SHALL
accept an optional ordered `properties` mapping using the project member declaration grammar. A value for a local
declaration named `name` SHALL use `fields["self.name"]` in that entry. A requirement for that declaration SHALL use the
same key in `requires`. Omitting the field SHALL preserve the declaration. Existing entries without `properties` SHALL
retain their meaning.

#### Scenario: An empty local property survives reopening

- **WHEN** a reader saves the string declaration `review-note` on a function and leaves its value unset
- **THEN** its anchored entry contains `properties: {review-note: string}` or the equivalent detailed declaration
- **AND** reopening the project shows the empty writable row without adding a tag to the function

#### Scenario: A local value shares a name with an inherited value

- **WHEN** the function stores its own priority as 3 and a review priority as 1
- **THEN** one entry can contain `properties: {priority: integer}`, `fields["self.priority"]: 3` and
  `fields["review.priority"]: 1`
- **AND** assigning either value preserves the other, the anchor and unrelated fields

#### Scenario: Extend a project or plugin tag

- **WHEN** a reader adds a property on an eligible tag and reopens the project
- **THEN** its declaration and constraints come from project configuration and appear on nodes carrying that tag
  directly or transitively
- **AND** the installed plugin package and source files retain their original bytes

### Requirement: Supply project property values on a tag definition

Project `tag-definitions.<id>.fields` SHALL accept qualified, reachable project properties and enforce their declared
types and allowed values. Each value SHALL belong to the tag identified by `<id>`.

#### Scenario: Validate a project tag's field

- **WHEN** a project tag supplies a field for an undeclared property or stores a value outside its declaration
- **THEN** Ardent diagnoses the invalid configuration and preserves the project files

### Requirement: Validate declared types and allowed values

Readers SHALL be able to constrain a property to fixed typed options or restrict reference choices by tag. Reference
choices SHALL use the target's effective type and tags, including inherited tags. The picker and the save operation
SHALL enforce the same restriction against current project data.

#### Scenario: Choose from fixed options

- **WHEN** a reader declares a string property with the options `todo` and `done` and reopens the project
- **THEN** the editor offers those choices in declaration order and an attempt to store `later` preserves the old value

#### Scenario: Restrict a reference by the target's tag

- **WHEN** a reference declaration restricts its targets to `review`, and candidates carry `review` directly, inherit it
  through another tag, or have no path to it
- **THEN** the first two targets are eligible and the unrelated target is excluded
- **AND** saving a candidate that has since lost its qualifying tag fails without changing stored data

#### Scenario: Save against an obsolete owner or declaration

- **WHEN** another session declares the same name on the same owner, closes the owner to additions, or removes the
  targeted node before a draft is saved
- **THEN** Ardent rejects the stale addition, identifies the conflict and preserves the other session's edits

### Requirement: Follow references in project configuration

Ardent SHALL track the targets of Reference values in tag fields, named child defaults and fixed choices. It SHALL use
the same path, fingerprint and resolution rules as references in view entries. Project `config.yaml` SHALL accept an
optional `refs` list containing those target records. A reader SHALL be able to change or remove an outgoing reference
by editing its marker. Sync SHALL preserve unrelated settings and comments.

#### Scenario: A previously resolved tag field loses its target

- **WHEN** a node referenced by a project tag field disappears outside Ardent and sync cannot reattach it
- **THEN** sync records an orphan and succeeds if the rest of the project is valid
- **AND** a newly entered reference to an unknown target still produces an error

#### Scenario: Preserve a selected fixed String

- **GIVEN** a project or node-local String property has the fixed choice `See @[people.md#Ada]`
- **WHEN** the reader selects that choice and then renames or deletes Ada
- **THEN** the selected String and its allowed choice keep their exact text
- **AND** Reference values and inline references in free text follow the target

#### Scenario: Rename selected and unselected targets

- **GIVEN** a project property offers Ada and Grace as fixed Reference choices and a node selects Ada
- **WHEN** the enclosing source file moves and the reader rebuilds the cache
- **THEN** both choices point to their nodes in the new file, in their original order
- **AND** tag fields, named child defaults and the selected node value that pointed to Ada use her new path

#### Scenario: Reorder siblings with identical content

- **WHEN** an Ardent action moves two siblings with identical fingerprints and verifies their new positions
- **THEN** references in project configuration and view entries continue to point to their original siblings

#### Scenario: Delete the first of three numbered items

- **GIVEN** project configuration and view entries refer to the second and third items
- **WHEN** an Ardent deletion removes the first item and verifies the survivors at positions one and two
- **THEN** the references follow the second and third items to those positions, even if they have identical content
- **AND** another sync preserves the updated paths

#### Scenario: A surviving node takes the path of a deleted node

- **GIVEN** a property offers two numbered siblings as fixed choices and a view entry refers to both
- **WHEN** an Ardent action deletes the first sibling and the second takes its path
- **THEN** the first choice, its saved values and any view anchors for that node retain the former path in a distinct
  orphan address even when both siblings have identical fingerprints
- **AND** the second choice and its saved values still resolve to the surviving node
- **AND** deleting another node at the same path produces a separate orphan
- **AND** clearing the cache and syncing preserves each identity

### Requirement: Recover saved references after a deletion

Before publishing a verified deletion that changes saved references, Ardent SHALL write a
`.ardent/.pending-reorder.yaml` record with the deletion ID, subtree root, referenced targets’ fingerprints, survivor
path changes and affected file revisions. Recovery SHALL finish interrupted updates with that same ID, even after the
derived cache is cleared. Deletion records SHALL use schema 1.

#### Scenario: An interruption occurs during publication

- **GIVEN** Ardent has published the edited source and only some of the affected view files
- **WHEN** the reader clears the cache and runs sync
- **THEN** recovery finishes the remaining files with the recorded deletion ID
- **AND** another sync preserves the updated files

### Requirement: Recover tag views with their original fixed String declarations

When a verified move or deletion changes an `@tags.yaml` view, Ardent SHALL write a schema 1 journal. Its
`fixed-string-fields` list SHALL contain the qualified names of the project fixed String fields present in the affected
tag views, including an empty list when there are none. Recovery SHALL use that list and each view entry’s node-local
declarations to reproduce the recorded revision. When the list is absent, recovery SHALL reproduce the recorded revision
before it writes a view.

#### Scenario: A declaration changes after source publication

- **GIVEN** a fixed String and a Reference hold the same marker in a tag view
- **WHEN** a move or deletion is interrupted, the fixed String restriction is removed, and the reader clears the cache
  and runs sync
- **THEN** recovery preserves the String, updates the Reference and leaves the independent declaration edit intact
- **AND** a String that became fixed after the interruption follows the rules in effect when the action began

### Requirement: Preserve owned empty values across reopening

An entity SHALL retain ownership of a cleared property across reopening, anchor reconciliation and a cache rebuild.
Ardent SHALL write config and view schema 1. A record with owned empty values SHALL list distinct qualified keys under
`owned-empty` beside its fields. A populated field SHALL NOT also appear in that list.

#### Scenario: Reset a named child's Reference default

- **WHEN** a reader resets a named child's optional Tag or Reference default under `child-defaults`
- **THEN** the child's property key stores `""`, so it keeps no selection after its prototype changes

#### Scenario: An empty local value survives a move

- **GIVEN** a node clears an inherited optional Reference and its provider later changes the value
- **WHEN** sync reattaches the node's anchor after a rename, the cache is rebuilt and the project reopens
- **THEN** the node still has no selection and a newly constructed inheritor sees the new provider value

#### Scenario: Open a project from before list editing

- **WHEN** a reader opens an older project with a fixed empty list on a String property
- **THEN** a previously unlisted String can be saved
- **AND** opening the project alone preserves authored files

### Requirement: Commit declaration edits with their affected uses

The host SHALL commit a rename, replacement, requirement or inheritance change and its affected records as one
recoverable edit. It SHALL preserve unrelated fields, reference identities and other declarations with the same label.
The durable `.pending-reorder.yaml` record SHALL use schema 1 and record under `writes` each affected config or tag view
path, its prior revision or absence, and its intended contents.

#### Scenario: Recover a replacement

- **GIVEN** an approved replacement covers the project configuration and several anchored view entries, including an
  orphaned entry for this declaration
- **WHEN** the process stops partway through publication and sync resumes after a cache rebuild
- **THEN** the picker and all affected saved uses agree after recovery and a second sync makes no further replacement
- **AND** a literal String that resembles a reference keeps its text and an unrelated reference keeps its target

#### Scenario: The affected uses change after preview

- **WHEN** another session adds a use, changes a target or writes a different choice before the reader confirms
- **THEN** the host reports that the preview is stale and preserves the other session's edit
- **AND** the reader can review the new effects before saving
- **WHEN** an external edit introduces a use in a previously unaffected tag view while the host stages a rename
- **THEN** the host detects the change before publishing the recovery record and preserves both the declaration and the
  external edit

#### Scenario: A local declaration loses its source during an edit

- **WHEN** a reader changes a node-local fixed choice and the source file changes while Ardent stages the edit
- **THEN** Ardent reports the stale edit and preserves the saved declaration and values

#### Scenario: Shared declarations keep their order

- **GIVEN** two tags share an ordered property mapping through a YAML alias
- **WHEN** a reader changes the allowed values on either tag
- **THEN** each tag keeps its property order and only the selected declaration changes

#### Scenario: An edit cannot be published

- **WHEN** the reader cancels, a value is invalid or an affected record cannot be read
- **THEN** the host preserves the saved declaration and values
- **WHEN** recovery encounters a competing edit to an affected record
- **THEN** it preserves that edit and reports the conflict

#### Scenario: Recover an interrupted requirement edit

- **WHEN** publication stops after saving a requirement but before all affected tag views are written
- **THEN** sync completes the approved edit exactly once when recorded revisions match
- **AND** a conflicting revision preserves the conflicting data and recovery record and identifies the file

### Requirement: Encode typed list declarations and values

Project config and local view declarations SHALL use schema 1 for a typed list declaration. The value type SHALL accept
`list<string>`, `list<boolean>`, `list<integer>`, `list<number>`, `list<tag>`, `list<reference>`, `list<action>`,
`list<argument>`, `list<node>` and `list<value>`. A supplied list value SHALL be a flat YAML sequence of items of the
declared type.

#### Scenario: Round-trip a typed list

- **WHEN** a reader saves a list containing repeated integers or String items containing commas
- **THEN** reopening restores the same sequence, item types and boundaries

#### Scenario: Copy an action list

- **WHEN** a reader copies `system.tag.actions` onto a node and saves action references on that copy
- **THEN** reopening restores its List<Action> declaration and the saved references in order
- **AND** the copy contributes no action grants

### Requirement: Store typed field values on a format tag extension

A schema 1 project SHALL accept qualified project property values in `fields` on a format tag under `tag-extensions`.
Type checks, ownership and prototype lookup SHALL follow the same rules as on a project-defined tag.

#### Scenario: Reopen a list supplied by a format tag extension

- **GIVEN** a format tag extension declares an integer list with fixed choices and supplies `[2, 1]` in `fields`
- **WHEN** the project is reopened
- **THEN** the tag and its inheriting nodes read the saved integers in order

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

### Requirement: Store typed ranges

A Range declaration SHALL accept two signed 64-bit integers in the scalar spelling `start..end`, with start less than or
equal to end. Both fields SHALL be available to CEL. A String declaration SHALL preserve the same scalar as text.

#### Scenario: Read a saved range

- **GIVEN** a Range field saved as `foo: 12..27`
- **WHEN** Ardent reopens the project
- **THEN** the field shows `12..27` and CEL can read its integer fields `start` and `end`

### Requirement: Declare plugin dependencies in schema 1

A schema-1 `plugin.yaml` SHALL accept an optional `dependencies` mapping from plugin names to required kinds (`format`,
`view` or `value`). An omitted mapping SHALL mean no dependencies. A value plugin SHALL identify its component with the
relative `component` path. Ardent SHALL reject duplicate names and unknown kinds.

#### Scenario: Declare the Markdown task dependencies

- **WHEN** the installed `markdown-task` manifest contains `dependencies: {markdown: format, datetime: value}`
- **THEN** init identifies Markdown as a required format plugin and datetime as a required value plugin

#### Scenario: Open a project with an older manifest

- **WHEN** a schema-1 view manifest omits `dependencies` and declares a String property
- **THEN** the view loads with the existing property type and no additional packages required

### Requirement: Store explicit value plugin selections

Project `config.yaml` SHALL accept an optional schema-1 `value_plugins` mapping from plugin names to empty settings
mappings. An absent mapping SHALL mean no explicit value plugin selections. Dependencies alone SHALL add no keys to the
saved configuration.

#### Scenario: Select a provider directly

- **WHEN** a reader selects only `datetime` and confirms init
- **THEN** the configuration contains the equivalent of `value_plugins: {datetime: {}}` and empty format and view
  mappings
- **AND** the next init shows `datetime` selected independently

### Requirement: Encode a plugin property as a qualified type and a text value

A schema-1 property declaration SHALL accept `type: <plugin>.<type>`. A stored plugin value SHALL use the text that its
provider validates. The property declaration SHALL supply the type on reopen. A date-only `datetime.DateTime` SHALL use
one `YYYY-MM-DD` string. An unset deadline SHALL have no stored field.

#### Scenario: Read a scalar as a composite

- **WHEN** a declaration specifies `type: datetime.DateTime` and the supplying view entry has `deadline: "2028-02-29"`
  under `fields`
- **THEN** the reopened property has date `2028-02-29` and time unset
- **AND** the view file retains its original bytes

### Requirement: Separate bases from value types

Tag and command declarations SHALL use `base` for direct inheritance. Member declarations SHALL use `type` for their
value type. Ardent SHALL reject obsolete keys without rewriting the file.

#### Scenario: Declare a date on a derived tag

- **WHEN** a project defines `issue` and `bug: {base: issue, properties: {due: {type: datetime.DateTime}}}`
- **THEN** reopening the project preserves the base and property type without storing a second base on `due`

### Requirement: Preserve formula ownership in property declarations

Detailed project and node-local declarations SHALL distinguish an omitted `formula` (inherit), a CEL expression string
(override) and YAML `formula: null` (explicitly clear). An empty expression SHALL be invalid. A formula change SHALL
affect only its declaration. Ardent SHALL keep schema 1 and preserve unrelated data. Opening a project SHALL NOT rewrite
declarations.

#### Scenario: Change a list formula and reopen

- **GIVEN** a project declares `labels` with `formula: "union(this)"` and an inheritor stores `[b, c]`
- **WHEN** a reader saves `replace(this)`, syncs and reopens
- **THEN** the inheritor still stores `[b, c]` and displays only that list
- **AND** restoring `union(this)` makes ancestor contributions visible again without copying them into the view

#### Scenario: Clear and restore a formula

- **WHEN** a reader clears the formula of a project property and a node-local property and reopens
- **THEN** both declarations store `formula: null` and their local values are unchanged
- **WHEN** the reader restores each formula and reopens
- **THEN** each declaration omits the override and inherits the formula of its property prototype

#### Scenario: Distinguish a cleared formula from an absent result

- **GIVEN** a property stores 4 locally
- **WHEN** a reader saves `formula: "null"` and reopens
- **THEN** the expression evaluates successfully and the property is unset
- **WHEN** the reader saves `formula: null` and reopens
- **THEN** the formula is absent and the property shows the original 4

### Requirement: Read declarations from before formula inheritance

Ardent SHALL read legacy `inherit-value: false` as a cleared formula and true or omission on an ordinary property as
inherited replacement. It SHALL preserve existing computed expressions, templates and explicit ownership. Saving a
migrated declaration SHALL use the formula representation. Ardent SHALL reject conflicting declarations by qualified
name and preserve the original files.

#### Scenario: Open a mixed project

- **WHEN** a reader opens a project with an ordinary shorthand property, a Boolean inheritance setting in a node-local
  declaration and a property supplied by an existing `computed` expression
- **THEN** the shorthand property follows its provider and the node-local setting retains its meaning
- **AND** the existing expression still evaluates against the receiving node
- **AND** a previously detached receiver retains its own value or explicit absence

#### Scenario: Migrate a property prototype

- **WHEN** a project property prototype uses the old `system.property.inherit-value` field set to false
- **THEN** its formula is explicitly absent and a property copied from it keeps that setting
- **AND** editing the declaration does not recreate the retired Boolean setting

#### Scenario: Reject ambiguous input

- **WHEN** the same declaration specifies both `formula` and `inherit-value` or supplies two competing expressions for
  the same property on the same owner
- **THEN** Ardent names the declaration and conflicting settings without choosing one silently

### Requirement: Preserve local contributions across formula evaluation and restoration

Ardent SHALL store local values in `fields` and explicit local absence in `owned-empty` where these records apply.
Evaluating a formula SHALL NOT write either. Restoring a value SHALL remove its local field or absence marker without
changing the declaration, other fields or the provider. The distinction SHALL survive sync, anchor reconciliation, cache
rebuild and reopen.

#### Scenario: Clear, restore and follow a provider

- **GIVEN** a tag and a node each inherit an optional priority of 3 through `replace(this)`
- **WHEN** both clear the priority, the provider changes to 5 and the reader syncs and reopens
- **THEN** both still have an absence marker and neither displays 5
- **WHEN** one stores zero and both use `@restore-value` before a cache rebuild and reopen
- **THEN** both display 5 and neither stores the priority key in `fields` or `owned-empty`
- **AND** later provider edits reach both receivers

#### Scenario: Preserve the input of an absent result

- **WHEN** a formula returns `null` for a stored zero and the reader syncs and reopens
- **THEN** the field still contains zero, no absence marker was added and the effective property is unset

### Requirement: Store local property requirements by identity

In schema 1, tag definitions and extensions SHALL accept `requires` as a list of qualified property names. Saving SHALL
preserve local contributions only and omit the former per-property Boolean. Ardent SHALL carry references through
renames and reject unresolved names without rewriting the files. A local list SHALL NOT mask a requirement supplied by a
provider.

#### Scenario: Save an inherited requirement

- **WHEN** `review` has base `issue` and locally requires `issue.priority`
- **THEN** `review` saves `requires: [issue.priority]` and `issue` remains unchanged
- **WHEN** the owner renames the property to `rank`
- **THEN** the saved requirement follows `issue.rank` and still applies after reopening

### Requirement: Read declarations with legacy required flags

Ardent SHALL read a legacy property’s `required: true` as a requirement on its declaring owner. False or omission SHALL
add none. A legacy node-local requirement SHALL stay on that node alone. Opening SHALL preserve authored records. Saving
the affected declaration SHALL migrate its flag to the owner's local list. Ardent SHALL report ambiguous mappings and
preserve the original files.

#### Scenario: Migrate a project and a node-local declaration

- **WHEN** a project member and a node-local member with the same short name both carry the old flag
- **THEN** each owner retains its independent requirement and value
- **WHEN** the reader saves both declarations
- **THEN** the tag definition and the node's tag view entry each hold their own `requires` list
- **AND** neither property writes the old flag and an action argument's `required` flag remains intact

### Requirement: Store only explicit local values

Adding or removing a requirement SHALL change only the declaration. Ardent SHALL preserve local values and `owned-empty`
markers. Only an explicit value supplied for a node SHALL create a local field on that node.

#### Scenario: Preserve the original value across provider changes

- **WHEN** a reader requires priority on 100 issues with no local priority and a declared default of 5
- **THEN** no issue acquires a local field or a new tag view entry
- **WHEN** a prototype supplies 9 and the project reopens after a cache rebuild
- **THEN** the issues inherit 9

#### Scenario: Edit and restore independently

- **WHEN** one issue saves 3 and another restores an inherited 9
- **THEN** the first owns 3 and the second follows its provider
- **AND** removing the requirement leaves both values intact
- **WHEN** a later node receives the same node path as a removed issue without inheriting its anchor
- **THEN** the later node does not acquire the removed issue's local priority

#### Scenario: Initialize a previously cleared property

- **GIVEN** one issue has explicitly cleared its priority and another inherits a valid priority
- **WHEN** the reader adds a requirement for priority
- **THEN** the first entry keeps its `owned-empty` marker and the issue reports a missing priority
- **AND** the second issue keeps following its provider without a local priority
- **WHEN** the reader then sets the first priority to 4
- **THEN** the first entry owns 4 and its `owned-empty` marker disappears

### Requirement: Store rules with their declaring owner

Schema 1 project tag definitions and extensions SHALL accept an optional ordered `invariants` list and an optional
`preconditions` mapping from action ID to ordered rule list. Each item SHALL contain a nonempty local `name`, a
`formula` expression and a nonempty `message`. It MAY include a `description`. Ardent SHALL save only the local
contribution and preserve existing grants, provider declarations and unrelated data.

#### Scenario: Strengthen a plugin action in one project

- **WHEN** a reader adds a check on inherited `@task.markDone` to `#task.recurring` and reopens the project
- **THEN** the project extension for `task.recurring` contains that rule under `preconditions` keyed by `task.markDone`
- **AND** the installed plugin and the `actions` list remain unchanged
- **AND** the inherited check still applies without a copy in the extension

#### Scenario: Reject an invalid declaration

- **WHEN** an edit supplies a duplicate rule identity, an empty message or an unknown action
- **THEN** Ardent names the owner and offending declaration and preserves the previous configuration
- **AND** a project cannot replace a plugin rule by reusing its identity

#### Scenario: Save an invalid project rule for repair

- **WHEN** a reader saves a structurally valid project rule with a malformed formula
- **THEN** the saved rule keeps the formula and the error outline identifies its owner
- **AND** an invalid precondition blocks its action until repaired

#### Scenario: Keep earlier projects unchanged

- **WHEN** a project without rule keys opens, syncs and reopens
- **THEN** the project contributes no rules and Ardent adds no empty keys or per-node copies
- **AND** removing the final local rule leaves inherited rules in force

### Requirement: Preserve the checked heading replacements

Before saving a heading rename that affects other files, Ardent SHALL flush a private schema 1
`.ardent/.pending-reorder.yaml` receipt. Its `heading` mapping SHALL contain a `checksum` for the whole plan and
`replacements` with each file's original hash or absence and final text and hash or removal. Moves SHALL include
destinations and any intermediate text and hash. Ardent SHALL continue to read earlier receipts.

#### Scenario: An interruption drops the last replacement

- **WHEN** a receipt loses a complete file entry but still parses as YAML
- **THEN** sync reports the checksum mismatch and keeps the receipt without applying any replacements

#### Scenario: An earlier heading receipt lists replacements directly

- **WHEN** a schema 1 receipt lists the files under `heading` without a checksum
- **THEN** sync checks the individual revisions and resumes the saved plan

#### Scenario: An interruption leaves a view with both incoming and outgoing entries

- **WHEN** a rename stops after adding incoming entries to a view that also sends entries elsewhere
- **THEN** sync recognizes the recorded intermediate revision, checks each destination and saves the final view
- **AND** an edit to a destination preserves the external changes, the pending originals and the receipt

#### Scenario: A replacement cannot be recovered exactly

- **WHEN** the encoded record exceeds 64 MiB or reading it back changes the planned replacements
- **THEN** Ardent rejects the rename before replacing the source
- **WHEN** sync reads replacement text that differs from its stored hash
- **THEN** sync preserves the pending files and reports the invalid receipt

#### Scenario: An earlier receipt has only path rewrites

- **WHEN** a schema 1 receipt without a `heading` mapping identifies the affected files by revision
- **THEN** sync uses its recorded path changes and hashes to finish the interrupted reorder

### Requirement: Record a view removal before moving the original

Before capturing a view for removal, Ardent SHALL flush a private schema 1 record at
`.ardent/.workspace-moves/view-removal.yaml`. The record SHALL bind the original and private paths to the identities of
the file and both directories with a checksum. Ardent SHALL mark verification in the private directory before unlinking
the original. It SHALL retain the record until it has flushed the removal or restoration, or confirmed that capture
never moved the file.

#### Scenario: The original is missing

- **WHEN** both paths are empty and Ardent has no verification marker
- **THEN** sync reports the incomplete removal and keeps the record
- **WHEN** the verified removal completed before an interruption
- **THEN** sync flushes the affected directories and clears the record

#### Scenario: An editor replaces the file before capture

- **WHEN** the private directory is empty and the original path holds the editor's replacement
- **THEN** Ardent clears the unused capture record and leaves the replacement in place
- **AND** the pending move still checks the current view before removing it

#### Scenario: The recorded location changed

- **WHEN** the record fails its checksum or a directory or captured file has a different identity
- **THEN** sync leaves the files and record in place and reports the conflict
