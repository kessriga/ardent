# Format components

## ADDED Requirements

### Requirement: Supply tag expressions on a format type

A format package SHALL be able to attach prototype tags and computed property declarations to its component's local
types through its manifest. The host SHALL resolve local type names in the format namespace and apply the declarations
in project and single-file browsing.

#### Scenario: Load the bundled Markdown list declaration

- **WHEN** Ardent loads the Markdown package
- **THEN** the list type includes `utils.check-counter` and supplies the conditional template for `system.node.label`
- **AND** a package that names an unknown local type in its manifest tag settings receives a declaration error
