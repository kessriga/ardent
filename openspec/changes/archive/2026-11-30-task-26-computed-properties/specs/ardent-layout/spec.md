# Project configuration for computed properties

## ADDED Requirements

### Requirement: Configure computed properties by format and node kind

Project `config.yaml` SHALL accept an optional `computed` mapping keyed first by format plugin name and then by exact
node kind. Each rule SHALL accept a `properties` mapping from user-chosen names to CEL expressions and an optional
`name` template. Property names SHALL start with an ASCII letter or underscore and may also contain digits and hyphens
after the first character. The name `label` is reserved for the ordinary outline label.

#### Scenario: Apply a project rule to Markdown headings

- **WHEN** the project config contains the following setting and the reader opens a Markdown document

  ```yaml
  computed:
    markdown:
      heading:
        properties:
          checked_count: >-
            descendants.filter(n, n.kind == "item" && has(n.properties.checked) && n.properties.checked == "true").size()
          task_count: >-
            descendants.filter(n, n.kind == "item" && has(n.properties.checked)).size()
        name: '$label [$checked_count/$task_count]'
  ```

- **THEN** Markdown headings receive the rule, and Markdown items and nodes from other formats keep their normal rows

#### Scenario: Open a project without computed properties

- **WHEN** a reader opens a project whose schema-1 configuration omits `computed`
- **THEN** its outline uses the ordinary labels and properties

#### Scenario: Misspell a format selector

- **WHEN** a computed rule selects `Markdown` or the reserved name `structure`
- **THEN** Ardent reports an invalid or reserved plugin name

#### Scenario: Try to redefine the ordinary label

- **WHEN** a rule defines a computed property called `label`
- **THEN** Ardent identifies that name as reserved and identifies the rule
