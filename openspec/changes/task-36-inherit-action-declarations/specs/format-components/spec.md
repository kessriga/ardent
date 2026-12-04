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

## ADDED Requirements

### Requirement: Select a source property as the primary node edit

A format MAY select a qualified source property for a tag’s primary edit. Ardent SHALL resolve the selection through the
effective type and enable it only when the instance can set that property. Older components MAY continue to use their
existing primary edit declarations.

#### Scenario: Use a property on an instance

- **WHEN** a format selects its receiver form property and offers a source edit on a receiver
- **THEN** the outline opens that property’s current value and saves it through the ordinary property action

### Requirement: Edit a keyword-backed Boolean property

A format MAY declare a single keyword for a Boolean source property. Ardent SHALL restrict that edit to inserting or
removing the declared keyword and its separator and SHALL verify that the resulting property has the requested value.

#### Scenario: Reject an unrelated source change

- **WHEN** a component prepares additional source text while setting a keyword-backed Boolean
- **THEN** Ardent rejects the edit and preserves the source
