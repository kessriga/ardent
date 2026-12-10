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

### Requirement: Call format functions from CEL

A format plugin MAY expose named functions over nodes through its component. The host SHALL bind each function under the
package name for the current document. A function SHALL declare its scalar result type. Invalid responses and calls
outside a function's domain SHALL produce diagnostics for the affected formulas.

#### Scenario: Use a plugin function inside a project formula

- **WHEN** a project formula visits Markdown heading descendants and calls `markdown.headingLevel(n)` on each
- **THEN** each call uses the selected descendant and the current Markdown source
- **AND** a component without function exports continues to supply its existing outline and properties
