# Custom tag declarations and stored values

## MODIFIED Requirements

### Requirement: Custom tag declarations and stored values
Each project tag SHALL declare its bases, a six-digit `#RRGGBB` color and each member's name and type. A member MAY give
its type alone or a mapping with `value-type`, an optional `description` and an optional Boolean `visible` (default
false). Entries SHALL store tag IDs in `fields.tags` and member values under declaration-qualified keys in `fields`.
Ardent SHALL validate references and value types and preserve invalid user data for correction.

#### Scenario: Distinguish two stored priorities

- **WHEN** an anchored entry has `tags: [urgent, review]`, `issue.priority: 3` and `review.priority: 1` under `fields`,
  and both declarations specify integers
- **THEN** the browser reads both values for that node and saving review priority 2 changes only `review.priority`
- **AND** an unknown tag or a text value for an integer field produces a diagnostic naming the file and offending key or
  tag

#### Scenario: Read existing declarations and write descriptions

- **WHEN** a project uses the earlier `type` and `inline` member keys
- **THEN** Ardent reads them as `value-type` and `visible`
- **AND** tag and member descriptions live with their declarations, while an authored node description lives in its
  per-source entry as `root.description`
