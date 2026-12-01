## ADDED Requirements

### Requirement: Edit inline visibility on a project-declared property

The browser SHALL allow the reader to edit the Boolean `visible` field when inspecting a property declared in the
project's tag definitions or tag extensions. It SHALL resolve inherited properties by their declaring tag. Built-in and
plugin declarations SHALL remain read-only.

#### Scenario: Show a project property inline

- **WHEN** the reader presses `p` on a project-declared property, selects `visible`, edits it to true and saves
- **THEN** the browser shows that property's existing values inline wherever the declaration applies, including after
  reopening the project
- **AND** the declaration retains its value type and other metadata and the stored node values are preserved

#### Scenario: Edit through a tag definition

- **WHEN** the reader inspects a tag using `t` and edits visibility on a member's declaration
- **THEN** the browser updates the same project declaration as it would through a node's property viewer
- **AND** other declarations with the same short name retain their own visibility

#### Scenario: Hide a property while inspecting it

- **WHEN** the reader changes `visible` to false
- **THEN** the browser removes the affected inline rows, keeps the property accessible in the full viewer and retains a
  valid selection

#### Scenario: Cancel or reject a draft

- **WHEN** the reader cancels, enters an invalid Boolean or saves after another edit has changed the declaration's
  visibility
- **THEN** the browser leaves the project configuration untouched by that draft and reports any validation or save
  conflict
