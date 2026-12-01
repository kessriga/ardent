## MODIFIED Requirements

### Requirement: Edit tag presentation in the declaration viewer

The browser SHALL allow readers to edit descriptions on project-defined tags and properties, colors on project-defined
tags, and the empty-node default on a selected tag. It SHALL preserve project changes after reopening. The gauge example
SHALL show its assigned reviewer inline by default. The property list SHALL omit hints about declaration ownership and
the scope of edits.

#### Scenario: Write the first description

- **WHEN** a reader inspects a project tag or one of its declared properties and edits its empty description
- **THEN** the browser shows the saved text on the declaration, including when a derived tag supplies the property
- **AND** clearing the description leaves the declaration available for another edit

#### Scenario: Preview a tag color

- **WHEN** a reader edits the color on a project tag and enters a valid six-digit hex color
- **THEN** the viewer previews that color before saving, and saving updates the tag labels
- **AND** cancelling or attempting to save an invalid color leaves the saved color intact

#### Scenario: Override an inherited or format-provided empty-node default

- **WHEN** the reader inspects a tag's empty-node default
- **THEN** the viewer shows the effective Boolean in the selected row without a declaration hint below the list
- **AND** saving a new Boolean sets the selected tag's default in the project configuration and refreshes the outline
- **AND** the source file, installed format package and node-specific overrides retain their original contents

#### Scenario: Show the reviewer in the example

- **WHEN** the reader opens the gauge example and shows inline properties on the reviewed function
- **THEN** they see `reviewer: Ada` without editing any project settings
