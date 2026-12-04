## MODIFIED Requirements

### Requirement: Optional descriptions for format declarations

A format plugin MAY describe its type tags and their property declarations. Its exported tag declaration SHALL list
additional local prototypes in `tags`. An empty list SHALL require no explicit structural ancestor. Ardent SHALL expose
supplied property descriptions to the reader. A component that omits documentation SHALL continue to open with its
existing declarations and values.

#### Scenario: Inspect a documented checkbox state

- **WHEN** a reader inspects the bundled Markdown checkbox's checked property
- **THEN** they can read its Boolean value type, its visibility and the plugin's explanation of the checkbox state

#### Scenario: Inherit a format declaration

- **WHEN** a plugin declares a property on `vis-item` and includes `vis-item` in the tags of `static`
- **THEN** the static inherits that same qualified property declaration
