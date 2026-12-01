# Named children in node paths

## MODIFIED Requirements

### Requirement: Positional suffixes

A tag-declared child name SHALL count as a named label even when it matches the node kind or has no source bytes. A
generic label (the fallback node kind for a node without a declared name or nonblank source label) SHALL always have a
one-based dotted position. A named node SHALL have a position only when siblings share its label. Positions SHALL count
siblings with the same original label in document order and start again under each parent.

#### Scenario: Two paragraphs

- **WHEN** the heading `Sync rules` in `docs/spec.md` has two paragraphs as children
- **THEN** their node paths are `docs/spec.md#Sync rules/paragraph.1` and `docs/spec.md#Sync rules/paragraph.2`

#### Scenario: Two headings with one name

- **WHEN** `README.md` has two headings `## Install` with the same parent
- **THEN** their node paths are `README.md#Install.1` and `README.md#Install.2`

#### Scenario: Literal dotted name

- **WHEN** two headings named Install share a parent with a heading named Install.1
- **THEN** their path segments are `Install.1`, `Install.2`, and `Install\.1` respectively

#### Scenario: An empty part of a function has a stable name

- **WHEN** a function gains an explicit return clause
- **THEN** the node path for its return part ends in `/return` both before and after the edit
