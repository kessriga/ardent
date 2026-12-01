# Format-defined type tags

## ADDED Requirements

### Requirement: Type tags for every scanned format

The host SHALL accept format-owned type declarations and typed source values from the matching scan revision. A plugin
SHALL be able to refine a node's type independently of its structural kind. For an existing scanner without tag support
the host SHALL interpret its emitted kinds as type declarations named `<format>.<kind>`. The host-created file root
SHALL use `<format>.file`. Type alone SHALL add no inline row.

#### Scenario: An existing scanner supplies only kinds

- **WHEN** a scanner named `demo` reports a child with kind `section`
- **THEN** the browser can inspect types `demo.file` and `demo.section`, navigate the original paths and preview the
  source

#### Scenario: A format refines a structural kind

- **WHEN** a format plugin identifies a checkbox among ordinary list items
- **THEN** the properties identify the checkbox type while its structural kind and sibling numbering remain those of an
  item
