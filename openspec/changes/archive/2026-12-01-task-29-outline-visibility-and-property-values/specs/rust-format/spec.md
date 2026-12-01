## ADDED Requirements

### Requirement: Visibility defaults for function parts

The Rust format SHALL set `show-when-empty` to false for `generic-params`, `params`, `return`, `where` and `body`. An
omitted part, an empty parameter list and an empty block SHALL count as empty. Spaces and line breaks between empty
delimiters SHALL preserve emptiness. A written return type, comment or statement SHALL count as source content.

#### Scenario: Plain function

- **WHEN** the source is `fn ping() {}` and none of its parts has additional content
- **THEN** the browser shows the function without any part rows and its outline model still contains all five part nodes

#### Scenario: Written unit, parameters and a constraint

- **WHEN** the source is `fn ping<T>(x: T) -> () where T: Copy { /* deliberate */ }`
- **THEN** all five part rows appear, including the unit return and the comment-only body

#### Scenario: Hide only empty parts of a signature

- **WHEN** the source is `trait C { fn ping( ) -> (); }`
- **THEN** the browser shows the `return` child and hides the other four parts
