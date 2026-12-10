# yaml-format Specification

## Purpose
Let readers navigate YAML source files by key, inspect individual sequence items and select the source that defines each
node.

## Requirements

### Requirement: Recognize YAML source files

Ardent SHALL bundle a format plugin named `yaml`. When enabled, its default patterns SHALL match `.yaml` and `.yml`. It
SHALL follow the existing sync, scan validation and syntax diagnostic rules.

#### Scenario: Browse both file extensions

- **WHEN** the reader enables the bundled plugin and syncs a project with tracked `config.yaml` and
  `deploy/services.yml`
- **THEN** the outline browser can open both files and show their YAML structure

### Requirement: Outline mapping entries and sequence items

The plugin SHALL emit mapping entries and individual sequence items in source order. A scalar key SHALL name its entry.
Each entry or item SHALL cover its written value, including nested entries. Each sequence item SHALL receive the list
presentation from `#utils.li`. Block and flow forms SHALL produce the same hierarchy. Scalar-valued entries SHALL supply
their scalar content for presentation rules.

#### Scenario: Select an individual service

- **WHEN** `config.yaml` contains `services: [{name: api, ports: [80, 443]}, {name: worker}]`
- **THEN** selecting `config.yaml#services/item.1` shows the first mapping and its two fields
- **AND** selecting `config.yaml#services/item.1/ports/item.2` shows `443`
- **AND** writing the same sequence with indented dashes yields the same node paths

#### Scenario: Inspect a root sequence with repeated values

- **WHEN** a file contains `[red, red, [blue]]`
- **THEN** its root has three separately selectable items in written order
- **AND** the path of the nested blue item ends in `item.3/item.1`

#### Scenario: Use an explicit service tag in the example project

- **WHEN** the reader opens the YAML file under `examples/` with two mappings that each have a `name` field and assigns
  the project's `#service` tag to the first item
- **THEN** the outline shows `item.1: api` for the first row and `item.2` for the second
- **AND** reopening the example with that assignment saved reproduces both rows

### Requirement: Keep aliases at their source locations

An alias SHALL be a leaf at the location where it is written. A collection with a YAML anchor SHALL own its written
children. Selecting an alias entry SHALL show its own source range.

#### Scenario: Preview a shared mapping

- **WHEN** a mapping at `defaults: &base` contains `timeout: 10` and a service entry reads `api: *base`
- **THEN** selecting `api` shows `api: *base`, and the only `timeout` child belongs to `defaults`

#### Scenario: Reach an enclosing sequence through an alias

- **WHEN** the source reads `loop: &loop [*loop]`
- **THEN** the outline contains one leaf item under `loop` and traversal terminates there

### Requirement: Group documents only in multi-document streams

A single document SHALL place its entries directly under the file root, including when it starts with an explicit
document marker. A stream with multiple documents SHALL give each document its own selectable node with a one-based
dotted position in source order.

#### Scenario: Add a second document

- **WHEN** the only document in `config.yaml` begins with `---` and has a `services` key
- **THEN** that entry's node path is `config.yaml#services`
- **WHEN** a second document with its own `services` key is appended
- **THEN** the paths become `config.yaml#document.1/services` and `config.yaml#document.2/services`
- **AND** deleting the second document restores `config.yaml#services`

### Requirement: Edit written scalar values

The YAML plugin SHALL offer `set-property system.node.content` on entries and items with a written scalar. The editor
SHALL open the decoded scalar. Saving SHALL preserve the mapping key, item position, comments and surrounding source.
Collections, aliases and missing values SHALL have no content edit. A stale or unrepresentable edit SHALL leave the file
unchanged.

#### Scenario: Change the port of a service

- **WHEN** the reader selects `port: 8080 # public` and saves `9090` through the outline or property inspector
- **THEN** the source reads `port: 9090 # public` and the same node displays `9090` after reopening
- **AND** the enclosing `services` sequence offers no value edit, including when the sequence is empty

#### Scenario: Preserve YAML scalar spelling

- **WHEN** the reader edits a quoted scalar or a scalar sequence item
- **THEN** the plugin preserves the existing quoting style when it can represent the new value and reopening yields the
  requested scalar
