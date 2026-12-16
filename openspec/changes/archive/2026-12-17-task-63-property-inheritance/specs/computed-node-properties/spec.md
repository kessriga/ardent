## MODIFIED Requirements

### Requirement: Evaluate properties for the configured node

Ardent SHALL evaluate inherited formulas independently. Each formula receives `node` and its `descendants` in document
order. Each input node exposes its kind, ordinary label, named source properties and resolved stored entries grouped by
enabled view plugin. A successful formula SHALL return absence or a value of the declared type, including typed lists,
text, integers, finite numbers, booleans, ranges and enabled plugin values.

#### Scenario: Count checkbox items in a section

- **WHEN** a heading with a section-counting tag contains two checked items, one unchecked item and a plain item, and
  its subheading contains one checked and one unchecked item
- **THEN** a count on the heading filtered by `in_section` shows 2/3, with the Markdown format plugin alone
- **AND** the subheading contributes to a formula using all `descendants`, which can count 3/5 across both sections

#### Scenario: Find deadlines from a particular view

- **WHEN** one unfinished item has two resolved markdown-task entries with a deadline and another has a deadline only
  from a different view plugin
- **THEN** a formula counting items with any markdown-task deadline counts one item
- **AND** orphaned entries contribute to neither item

### Requirement: Refresh values with their inputs

The browser SHALL update affected values and names on the next document refresh after a checkbox, stored view field,
local contribution, ancestor contribution, formula, tag assignment, template or contributing plugin changes. An edit
through the browser SHALL refresh dependent rows after the save. Removing a tag assignment SHALL remove the values
supplied only through that assignment.

#### Scenario: Edit only a stored deadline

- **WHEN** a reader adds a stored deadline to an unfinished checkbox with no deadline and the document refreshes
- **THEN** the unfinished-with-deadline count increases by one while the checked and total counts keep their values
- **AND** checking that item increases the checked count and decreases the unfinished-with-deadline count

#### Scenario: Change a formula with the same source bytes

- **WHEN** a reader changes the checked-count formula to count unchecked items
- **THEN** the next refresh shows the revised result in both the property row and the label that uses the count

#### Scenario: An ancestor changes without a source edit

- **WHEN** an ancestor changes its list and the receiver contributes a local list under `union(this)`
- **THEN** the next refresh updates both the property and a dependent formula without changing the local list

## ADDED Requirements

### Requirement: Read local and inherited inputs from a formula

CEL SHALL bind `this` to the property on the receiving entity. `this.value` SHALL yield the typed local value or `null`
when no value is stored. The pure functions `replace(this)` and `union(this)` SHALL use the receiver's contributions
directly without calling its formula again. Other formulas reading the property SHALL see its effective value. Inherited
formulas SHALL run in the receiving context.

#### Scenario: Calculate from a local value

- **GIVEN** an Integer property with formula `this.value == null ? replace(this) : this.value * 2` and an ancestor
  supplying 3
- **WHEN** a node stores 4
- **THEN** the property and its consumers see 8 and the local value remains 4
- **WHEN** the node restores its value
- **THEN** the expression uses the ancestor's contribution of 3
- **WHEN** the node explicitly clears its value
- **THEN** replacement honors that clear and the property is unset

#### Scenario: Use union inside a custom formula

- **WHEN** a List of Integer with `union(this).filter(n, n > 0)` combines inherited `[2, -1]` with local `[2, 4]`
- **THEN** the result is the typed list `[2, 4]` and neither contribution changes

### Requirement: Distinguish successful absence from evaluation failure

For every declared result type, a final CEL `null` SHALL mean successful absence. It SHALL leave the effective property
unset without a diagnostic, fallback, default or write. Absence SHALL NOT satisfy a requirement. A type mismatch or
circular dependency SHALL produce a diagnostic naming the affected property. Evaluation SHALL preserve independent
results, existing work limits and the ban on side effects.

#### Scenario: Test presence after successful absence

- **WHEN** a formula for a String with an explicit default returns `null` after previously returning text
- **THEN** the text disappears and a presence test on the effective property returns false
- **AND** the default stays unused and the browser reports no evaluation error
- **WHEN** formulas return `""`, `false`, `0` or `[]` for their corresponding types
- **THEN** each value remains present

#### Scenario: Diagnose a cycle without blocking other rows

- **WHEN** an expression reads its own effective property directly or another property reads it back
- **THEN** Ardent identifies the circular dependency and omits the failed results
- **AND** the reader can still inspect the local contributions and unrelated formulas
- **WHEN** the expression instead reads only `this.value`
- **THEN** the local read does not cause a cycle

#### Scenario: Reject an incompatible result

- **WHEN** a formula for a List of Integer returns a list containing a Boolean
- **THEN** Ardent reports the declaration and type mismatch without publishing the result or modifying the input
