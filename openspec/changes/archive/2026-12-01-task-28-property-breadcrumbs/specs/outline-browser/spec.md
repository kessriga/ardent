# Property viewer breadcrumbs

## ADDED Requirements

### Requirement: Show the inspection path

The property viewer SHALL show the selected outline label and each opened property in navigation order on its bottom
border. When the path exceeds the available width, the viewer SHALL indicate its depth and prioritize the most recent
part of the path.

#### Scenario: Follow a property through two levels

- **WHEN** a reader inspects `review.priority` on `item.2`, then inspects its `value-type`
- **THEN** the bottom border reads `item.2 › review.priority › value-type`
- **AND** pressing Esc removes the last segment and returns to the preceding list
