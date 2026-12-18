# computed-node-properties Specification

## Purpose
Let readers calculate values from the current outline and its stored view fields using project-defined CEL expressions.

## Requirements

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

### Requirement: Read source ranges in formulas

Range inputs and results SHALL expose integer fields `start` and `end`. The built-in `sourceRange(node)` SHALL return
the scanned span, or `null` for a node without source syntax. An optional Range result of `null` SHALL leave the
property unset.

#### Scenario: Calculate the byte length of a child

- **GIVEN** a source-backed child whose span is `12..27`
- **WHEN** a formula evaluates `sourceRange(children[0]).end - sourceRange(children[0]).start` for that child
- **THEN** the result is 15

#### Scenario: Distinguish an unwritten Rust clause from an empty file

- **GIVEN** a Rust function without a `where` clause
- **WHEN** a formula evaluates `sourceRange(node)` on its `where` child
- **THEN** the result is `null`
- **AND** evaluating the same formula on an empty source file yields `0..0`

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

### Requirement: Read ordered direct children in CEL

Ardent SHALL expose `children` to a formula as a list of the selected node's direct children in source order with
zero-based CEL indexing. Child facts SHALL include intrinsic name and source properties, including scalar content where
supplied. Changes to child order, membership or content SHALL take effect on refresh. Existing `node` and `descendants`
inputs SHALL retain their meanings.

#### Scenario: Follow a position through a deletion

- **WHEN** a node has children A, B and C and a formula reads `children[1]`'s name
- **THEN** the displayed result is B
- **WHEN** A is deleted
- **THEN** the same expression gives C
- **WHEN** B is also deleted
- **THEN** the inspector reports an out-of-range evaluation and independent formulas still display their values

#### Scenario: Exclude grandchildren from a keyed lookup

- **WHEN** an item contains only `metadata: {name: api}` and its rule reads the direct child named `name`
- **THEN** the result identifies a missing child
- **WHEN** a sibling of `metadata` named `name` is added with value `worker`
- **THEN** the rule returns `worker`

### Requirement: Evaluate tag formulas on the receiving node

A node SHALL evaluate a formula inherited through its type or assigned tags against its own resolved inputs, including
the inherited or overridden summary key. Unrelated nodes SHALL retain their existing presentation. Formula, template and
dependency errors SHALL identify the failed property and preserve independent results within the existing evaluation
limits.

#### Scenario: Use one declaration on two nodes

- **WHEN** two tagged items inherit the same formula and select different scalar children through their effective
  `key-name` values
- **THEN** each item shows its own child's content, including after reopening the file
- **AND** removing the tag from one item removes that contribution only from that item

### Requirement: Apply a string template conditionally

A conditional template SHALL evaluate its `when` CEL predicate in the receiving node's context and within the document's
formula limits. A true predicate SHALL expand the `template` string. A false predicate SHALL yield the empty string. A
failed predicate SHALL identify the affected property in the inspector.

#### Scenario: Preserve the ordinary label of a plain list

- **WHEN** a Markdown list's item count goes from one to zero
- **THEN** the same list changes from its interpolated label to its ordinary label
- **AND** inspecting the label still shows the literal template

### Requirement: Read a plugin value by its declaration

CEL SHALL expose a populated plugin property under its qualified declaration key in `properties` on the receiving node,
its children and descendants. Unset values SHALL have no key. A typed read of invalid text or multiple supplying entries
SHALL identify the property and cause. The `views` map SHALL retain the original stored fields for each resolved entry.

#### Scenario: An older deadline is still present

- **WHEN** a checkbox stores `next Friday` and a formula reads it as `datetime.DateTime`
- **THEN** the formula reports the invalid `markdown.task.deadline` and publishes no result
- **AND** `node.views["markdown-task"][0].deadline` still yields `next Friday` and a presence count still includes it

#### Scenario: Two entries supply a deadline

- **WHEN** two entries on the same checkbox supply `markdown.task.deadline`
- **THEN** a typed read reports the ambiguous property and the reader can still inspect both entries in `node.views`

### Requirement: Compose plugin operations within the formula budget

CEL SHALL pass a typed property or operation result to a matching enabled operation and expose the returned value and
its fields to the rest of the formula. Calls SHALL count against the existing execution limits and SHALL preserve
source, configuration and stored view data. A failed operation SHALL invalidate only results that depend on it.

#### Scenario: Calculate a leap day and step back

- **GIVEN** a checkbox has one stored deadline of `2028-02-28`
- **WHEN** a formula evaluates `nextDate(node.properties["markdown.task.deadline"]).date`
- **THEN** the displayed result is `2028-02-29`
- **AND** `previousDate(nextDate(node.properties["markdown.task.deadline"]))` yields a DateTime dated `2028-02-28` with
  time unset
- **AND** the source and view entry retain their original bytes after evaluation and reopening

#### Scenario: Refresh a formula after a deadline edit

- **WHEN** the reader changes only the deadline to `2028-02-29`
- **THEN** the next date formula displays `2028-03-01` on refresh

#### Scenario: Reject a string or an excessive calculation

- **WHEN** a formula calls `nextDate("2028-02-28")` or exhausts its budget through repeated plugin calls
- **THEN** the inspector identifies the failed formula and the type error or execution limit
- **AND** an independent checkbox count still displays its result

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

### Requirement: Check the inputs of required formulas at declaration time

When loading or editing a declaration, Ardent SHALL verify that every property a required formula can read is itself
required in the context of that read. The check SHALL follow inherited formulas and transitive dependencies, including
conditional branches. It SHALL cover changes to formulas, requirements and prototype links before saving. An invalid
change SHALL identify the context and dependency path, preserve the prior state and leave optional inputs optional.

#### Scenario: An inherited calculation becomes required

- **GIVEN** `#task.task` declares optional start and due dates and the due date formula reads the start date
- **WHEN** `#task.recurring` requires only the due date
- **THEN** Ardent rejects the declaration and identifies `#task.recurring`, `⁘task.task.due` and `⁘task.task.start`,
  even if every current task has a start date
- **WHEN** the tag requires both dates
- **THEN** the declaration succeeds and the one-off context still permits clearing the start date

#### Scenario: Change a formula or weaken its inputs

- **GIVEN** required `total` reads required `subtotal` which reads required `quantity`
- **WHEN** a reader removes the last requirement for `quantity`, changes a base to lose it or edits `subtotal` to read
  optional `discount` in one branch
- **THEN** the declaration edit fails before publication and the diagnostic traces the affected dependencies
- **AND** no reader has to fill in `discount` to edit the node
- **WHEN** only an optional result reads `discount`
- **THEN** that dependency is permitted

#### Scenario: Distinguish the local input from a dependency

- **WHEN** a required property uses `this.value`, `replace(this)` or `union(this)`
- **THEN** reading its own contribution adds no dependency on another property
- **AND** an effective read that forms a dependency cycle fails validation

#### Scenario: A property read cannot be checked

- **WHEN** the input key depends on runtime data or the declaration cannot guarantee a required property on every
  referenced child
- **THEN** Ardent rejects requiring the result and identifies the unverified read
- **AND** the same expression remains available for an optional result under ordinary formula rules

### Requirement: Report an unsatisfied calculation without substituting a default

Ardent SHALL reject a required formula that is provably always absent. If a valid dependency graph still produces
absence or an evaluation error at runtime, Ardent SHALL preserve the inputs and identify the unsatisfied requirement
separately from any evaluation error. It SHALL NOT substitute a default for a calculated result or ask for an unrelated
optional value.

#### Scenario: Valid inputs do not guarantee a result

- **WHEN** a required calculation returns `null` for one input or divides by zero for another
- **THEN** the Inspector identifies the missing result in both cases and reports an evaluation error only for the
  division
- **AND** other properties remain accessible and no local replacement is written

### Requirement: Evaluate a rule on its receiving entity

Project and plugin rules SHALL use the same pure, bounded CEL evaluation and typed effective properties. Both kinds of
rule SHALL be able to read the receiver, its direct children and its descendants. A rule MAY read optional properties.
An invariant SHALL have no access to the clock or action arguments. A precondition SHALL also receive the typed action
arguments and the current date and time from a single host snapshot per check of the action.

#### Scenario: An optional input is absent

- **GIVEN** a one-off task has no frequency
- **WHEN** an invariant guards the comparison with `!has(node.properties.frequency)` using logical OR
- **THEN** the guard permits the missing input without requiring or initializing it
- **AND** an unguarded read of the missing input fails with the rule and target identified

#### Scenario: Read a calculated value on a child

- **WHEN** a rule sums scores on direct children and one score inherits a formula that doubles its local value of 4
- **THEN** that child contributes 8 and a grandchild contributes nothing
- **AND** a rule reading all descendants can include the grandchild

#### Scenario: Use a typed argument and a fresh clock

- **WHEN** a precondition compares an Integer argument to 10 and consults the date while another checks the time
- **THEN** the argument is numeric and both rules see the same instant even across midnight
- **AND** a new execution check reads the clock again
- **AND** declaring an invariant that reads either the clock or the argument fails

### Requirement: Require an affirmative Boolean result

Only Boolean `true` SHALL satisfy a rule. Ardent SHALL reject malformed or effectful expressions at declaration time and
block a write on false, absence, a wrong type, evaluation failure or an exhausted budget. The diagnostic SHALL include
the qualified rule, the target and the declared message, with the cause for invalid results. Evaluation SHALL leave user
data untouched.

#### Scenario: Reject an invalid rule before the first invocation

- **WHEN** a precondition calls an unknown function on `arguments.value` or returns `node.name` as its result
- **THEN** Ardent rejects the declaration even if no action has supplied a value yet

#### Scenario: Distinguish invalid results from a failed condition

- **WHEN** the rule yields `false`, `null`, the String `"true"` or a division error
- **THEN** each check fails and the reader can distinguish the condition, missing result, wrong type and error
- **AND** an ordinary optional property formula returning `null` still leaves the property unset

#### Scenario: Reject effects and bound work

- **WHEN** a rule calls an action operation or exceeds its evaluation limit
- **THEN** Ardent reports the declaration error or limit and invokes no effect
- **AND** independent properties remain available for inspection
