# computed-node-properties Specification

## Purpose
Let readers calculate values from the current outline and its stored view fields using project-defined CEL expressions.

## Requirements

### Requirement: Evaluate properties for the configured node

For the node at the configured path, Ardent SHALL expose `node` and its `descendants` in document order to each named
formula. Each input node SHALL expose its kind, ordinary label, source properties by name, and resolved stored entries
grouped by enabled view plugin. A successful expression yielding text, an integer, a finite floating-point number or a
boolean SHALL supply the value displayed in its inline row. Formulas SHALL evaluate independently.

#### Scenario: Count checkbox items in a section

- **WHEN** a heading contains two checked items, one unchecked item and a plain item, and its subheading contains one
  checked and one unchecked item
- **THEN** a count on the heading filtered by `in_section` shows 2/3, with the Markdown format plugin alone
- **AND** the subheading contributes to a formula using all `descendants`, which can count 3/5 across both sections

#### Scenario: Find deadlines from a particular view

- **WHEN** one unfinished item has two resolved markdown-task entries with a deadline and another has a deadline only
  from a different view plugin
- **THEN** a formula counting items with any markdown-task deadline counts one item
- **AND** orphaned entries contribute to neither item

### Requirement: Refresh values with their inputs

The browser SHALL update affected values and names on the next document refresh after a checkbox, stored view field,
formula, rule selection, template or contributing plugin changes. An edit through the browser SHALL refresh dependent
rows after the save. Removing a rule SHALL remove its contributions.

#### Scenario: Edit only a stored deadline

- **WHEN** a reader adds a stored deadline to an unfinished checkbox with no deadline and the document refreshes
- **THEN** the unfinished-with-deadline count increases by one while the checked and total counts keep their values
- **AND** checking that item increases the checked count and decreases the unfinished-with-deadline count

#### Scenario: Change a formula with the same source bytes

- **WHEN** a reader changes the checked-count formula to count unchecked items
- **THEN** the next refresh shows the revised result in both the property row and the configured name

### Requirement: Report failed calculations

Ardent SHALL enforce a finite work limit during evaluation. On invalid syntax, an evaluation error, an unsupported
result or exhaustion of the limit, the browser SHALL identify the failed property and the reason. It SHALL omit the
failed result for that node and keep independent successful properties available.

#### Scenario: Invalidate a previously valid count

- **WHEN** a reader replaces a working formula with invalid CEL or with an unguarded read of an absent field
- **THEN** the browser names the property, reports the error and removes its previous value

#### Scenario: A provider fails during refresh

- **WHEN** the browser cannot read a previously valid stored deadline file
- **THEN** it reports the error for the count that reads stored fields and omits that value
- **AND** the checkbox-only counts and their progress name remain available

#### Scenario: Another view fails

- **WHEN** a formula reads only markdown-task deadlines and another enabled view has an unreadable file
- **THEN** the browser keeps the deadline count and any name that uses it
- **AND** a formula that reads the whole view map reports the failed provider

#### Scenario: Bound work across a document

- **WHEN** a costly formula on one node uses its share of the document work limit
- **THEN** the browser names the property and the limit and displays independent counts
- **AND** the next document refresh starts with a fresh allowance

#### Scenario: Exceed the execution limit

- **WHEN** a valid formula with nested filters exceeds the evaluation budget
- **THEN** the reader sees a limit diagnostic naming that property, can navigate the outline and can inspect an
  independent successful count
