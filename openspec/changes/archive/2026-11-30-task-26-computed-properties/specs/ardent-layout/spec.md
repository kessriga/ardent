# Project configuration for computed properties

## ADDED Requirements

### Requirement: Define properties for one node

Project `config.yaml` SHALL key `computed` by format plugin name and exact node path. Only that node SHALL receive its
CEL `properties`, `strings` and optional `name`. Property names SHALL start with an ASCII letter or underscore and may
also contain digits and hyphens after the first character. The name `label` is reserved for the ordinary outline label.

#### Scenario: Give only the evening East ladder a progress name

- **WHEN** the project config contains the following setting

  ```yaml
  computed:
    markdown:
      'markdown/shift-log.md#North Pier shift log/Evening shift/East ladder':
        properties:
          checked_count: >-
            descendants.filter(n, n.in_section && n.kind == "item" &&
              has(n.properties.checked) && n.properties.checked == "true").size()
          task_count: >-
            descendants.filter(n, n.in_section && n.kind == "item" && has(n.properties.checked)).size()
        name: '$label [$checked_count/$task_count]'
  ```

- **THEN** the evening East ladder shows its progress and its property list includes the counts and `name`
- **AND** the morning East ladder, the parent headings and nodes in other files keep their ordinary rows

#### Scenario: Change a configured node path

- **WHEN** a reader moves or renames a heading so that its configured node path no longer exists
- **THEN** its definitions take effect again when the reader updates the path in the configuration

#### Scenario: Open a project without computed properties

- **WHEN** a reader opens a project whose schema-1 configuration omits `computed`
- **THEN** its outline uses the ordinary labels and properties

#### Scenario: Misspell a format selector

- **WHEN** a definition selects `Markdown` or the reserved name `structure`
- **THEN** Ardent reports an invalid or reserved plugin name

#### Scenario: Try to redefine the ordinary label

- **WHEN** a node definition includes a property called `label`
- **THEN** Ardent identifies the reserved name and the definition
