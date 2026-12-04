## MODIFIED Requirements

### Requirement: Describe entities and property declarations

The sole root `#root` SHALL declare an optional String property named `description`. Each entity owns its description. A
property declaration SHALL have immutable type `property`. The predefined `#property` SHALL extend `#root` and declare
`value-type` and Boolean `inline`. The latter opts a property into inline display. The inherited `show-when-empty` flag
determines whether an inline property appears beneath the node when empty. The full property viewer SHALL show empty
properties.

#### Scenario: Describe a property inherited along two paths

- **WHEN** a node inherits a described integer priority from a common base through two tags
- **THEN** its priority declaration has type `property`, value type Integer and its own visibility and description
- **AND** the node's description and priority value remain independent from that declaration
