# Spec Delta

## ADDED Requirements

### Requirement: Store a typed default on a property declaration

A detailed property declaration in schema 1 project configuration or a node-local view SHALL accept an optional
`default` key using the property's value encoding. Omitting the key SHALL leave the choice to the type. Ardent SHALL
validate explicit defaults on load and before saving a declaration, including changes to its constraints. Invalid input
SHALL identify the property and leave authored files intact.

#### Scenario: Reopen a property with a default

- **WHEN** a reader saves `priority: {type: integer, default: 5}` on a project tag or directly on a node and reopens
- **THEN** the declaration retains 5 without adding a priority value to any instance
- **AND** opening an older declaration with no `default` leaves its spelling and saved values intact

#### Scenario: Reject a conflicting declaration

- **GIVEN** a priority permits 1 through 10 and has an explicit default of 5
- **WHEN** the reader tries to save a default of 20 or restricts the allowed values to 1 and 2
- **THEN** Ardent names the priority and the failed constraint and preserves the previous declaration and values

#### Scenario: Validate a plugin default on a property

- **WHEN** a reader declares `due: {type: datetime.DateTime, default: "2028-02-29"}`
- **THEN** the declaration retains the provider's canonical text and the intrinsic default remains absent
- **WHEN** the reader changes the default to `2027-02-29` or the provider cannot validate it
- **THEN** the save fails without changing the prior declaration

#### Scenario: Follow a reference in a declaration

- **GIVEN** a Reference default names an eligible node and a fixed String default contains the same marker
- **WHEN** the target moves and sync resolves its new node path
- **THEN** the Reference default follows the same target as a fixed Reference choice and the String remains literal
- **AND** a new default naming a missing or ineligible target fails validation

### Requirement: Preserve explicit values and absence through sync

Ardent SHALL distinguish a missing field, a locally cleared field and a field containing `false`, `0`, `""` or `[]`. It
SHALL preserve those distinctions across sync, cache rebuild and reopen. The same four values SHALL survive as explicit
declaration defaults even when equal to their intrinsic defaults.

#### Scenario: Compare two nodes with the same optional properties

- **GIVEN** one node has no values and another explicitly stores `false`, `0`, `""` and `[]` in matching properties
- **WHEN** the reader syncs and reopens the project
- **THEN** the first node still lacks those fields and the second retains all four typed values
- **AND** neither node acquires local absence markers for those fields

#### Scenario: Clear an inherited value locally

- **WHEN** a reader clears an inherited priority and reopens after a cache rebuild
- **THEN** the node's `owned-empty` contains the qualified priority key and its `fields` omits that key
- **WHEN** the reader saves zero on that node and syncs
- **THEN** `fields` contains the integer zero and `owned-empty` no longer contains that key

#### Scenario: Preserve an explicit empty default

- **WHEN** a declaration with `default: []` survives a save and reopen
- **THEN** the declaration still contains the empty sequence and an unset instance has no list field

## MODIFIED Requirements

### Requirement: Optional keys

Ardent SHALL leave out an optional key that has no value and omit empty lists unless the list represents an explicit
property value or declaration default. It SHALL retain an explicit empty list in either position.

#### Scenario: Entry without references

- **WHEN** an entry's text values contain no reference
- **THEN** the entry has no `refs` key

#### Scenario: An empty list is a saved value

- **WHEN** a reader saves an empty list in `review.labels` on an entry with no references
- **THEN** the entry stores `review.labels: []` in `fields` and omits `refs`
