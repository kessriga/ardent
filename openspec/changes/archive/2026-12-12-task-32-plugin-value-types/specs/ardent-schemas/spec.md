# Value plugin declarations and storage

## ADDED Requirements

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

A schema-1 property declaration SHALL accept `value-type: <plugin>.<type>`. A stored plugin value SHALL use the text
that its provider validates. The property declaration SHALL supply the type on reopen. A date-only `datetime.DateTime`
SHALL use one `YYYY-MM-DD` string. An unset deadline SHALL have no stored field.

#### Scenario: Read a scalar as a composite

- **WHEN** a declaration specifies `value-type: datetime.DateTime` and the supplying view entry has
  `deadline: "2028-02-29"` under `fields`
- **THEN** the reopened property has date `2028-02-29` and time unset
- **AND** the view file retains its original bytes
