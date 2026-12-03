## ADDED Requirements

### Requirement: Discover editable source properties for the property viewer

A format plugin MAY report supported property declaration keys grouped by scan node for a file revision. The host SHALL
validate the result and intersect it with effective grants. A format without the batch export SHALL use its existing
edit discovery interface. Saving SHALL recheck the concrete target, grant and source revision.

#### Scenario: Discover editable Rust function properties

- **WHEN** a file contains a free function and a trait method
- **THEN** return type is editable on both and visibility is editable on the free function
