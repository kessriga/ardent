# Spec Delta

## ADDED Requirements

### Requirement: Check each expression in its declaring scope

Ardent SHALL check syntax, scope, permitted inputs, calls and types known to the CEL checker when loading or editing a
declaration. It SHALL preserve an invalid property formula and SHALL NOT execute an invalid program. The bounded CEL
runtime SHALL determine each result and report failures encountered on the selected inputs.

#### Scenario: A predicate fails on the first child

- **GIVEN** a dynamic value causes a predicate error only when a child exists
- **WHEN** a node gains its first child
- **THEN** the calculation reports the cause and identifies the receiver and formula
- **AND** the node remains editable

### Requirement: Let CEL choose the inputs it reads

Ardent SHALL supply the same bindings for a given declaration scope, receiver and invocation regardless of expression
structure. Only an executed CEL read SHALL establish a property dependency. Ardent SHALL resolve the receiver and its
collections on demand and share each binding for the duration of one evaluation.

#### Scenario: Compare a whole contribution

- **WHEN** a property formula evaluates `this == {}` on a node or tag with a contribution
- **THEN** CEL compares the entire contribution and returns false

#### Scenario: Compare placement arguments

- **WHEN** a move precondition tests `arguments != {}`
- **THEN** discovery and preview check it with the arguments of the same proposed placement

#### Scenario: A branch skips a large collection

- **WHEN** a formula skips the only branch that uses `descendants`
- **THEN** the descendants consume no input bytes

#### Scenario: Rename a child of a failing parent

- **WHEN** a reader renames a child while an invariant on its parent reads the name and still fails
- **THEN** the rename succeeds and the parent shows the current diagnostic
- **AND** checking only key membership works even when the value exceeds the input limit

#### Scenario: Count nodes without loading their fields

- **GIVEN** a node has 1,000 direct children and no other descendants
- **WHEN** a rule compares `size(children) == size(descendants)`
- **THEN** the comparison succeeds even when the labels together exceed the input limit
- **AND** selecting the same child's label through both collections loads that field once

#### Scenario: Check a stored value during a whole-map read

- **GIVEN** a checkbox stores an invalid date in `markdown.task.deadline`
- **WHEN** a rule counts, iterates over or compares the whole property map
- **THEN** Ardent reports the invalid deadline even after an earlier membership test
- **AND** a rule that only tests `"deadline" in node.properties` still sees the key

### Requirement: Enforce function contracts on the supplied values

Ardent SHALL require an `ardent.Node` for `listPosition`, `sourceRange` and format functions. Ardent SHALL require the
current property's contribution for `replace` and `union`. These checks SHALL apply to values selected at runtime.

#### Scenario: Pass a node through a collection

- **GIVEN** a heading has properties named `kind` and `list_position`
- **WHEN** a node function receives `node['properties']`
- **THEN** the function reports a receiver error even if the map has all the fields it would read
- **AND** the same function accepts the heading returned by `[node].only()`

#### Scenario: Use a property contribution through a collection

- **GIVEN** a required property has no answer and another property supplies a key named `replace` or `union`
- **WHEN** a formula passes `node['properties']` to the corresponding operation
- **THEN** the operation reports a receiver error and the other property cannot supply the answer
- **AND** the operation accepts the current contribution returned by `[this].only()`

### Requirement: Account for each map entry once

Property and view lookups SHALL fetch only the key chosen at runtime. Initial variables and all reads SHALL share one
input limit and execution budget. For the same reads, the order of membership checks, lookups and map completion SHALL
preserve the result or error, dependencies and input cost. Each transfer SHALL consume execution fuel.

#### Scenario: Enumerate a local property

- **GIVEN** a node has one local property `note` and the short name resolves to it
- **WHEN** a formula enumerates the property map
- **THEN** the map contains exactly `note` and `self.note`, both bound to the same property
- **AND** a key containing the internal view entry ID is absent even on direct lookup
- **AND** if the scope binds `note` to another declaration, `self.note` still selects the local value

#### Scenario: Select a key at runtime

- **GIVEN** the selected value fits the input limit and the entire property map exceeds it
- **WHEN** CEL evaluates `entity.properties['no' + 'te']`
- **THEN** Ardent supplies only the entry for `note`
- **AND** a repeated lookup of the same key reuses the value
- **AND** `size(entity.properties)` still reports the input limit

#### Scenario: Read a view through two paths

- **GIVEN** the same node appears in `children` and `descendants`
- **WHEN** a rule reads the same view key through both paths
- **THEN** the host sends the value once during that evaluation
- **AND** the next evaluation reads the current value again

#### Scenario: Complete a map after a lookup

- **GIVEN** a property map fits the input limit and sending a selected value twice would exceed it
- **WHEN** a formula reads that value and counts the entries in either order
- **THEN** both orders succeed with the same count and the same result
- **AND** both orders use the same input bytes, even at the 1 MiB limit
- **AND** an error that prevents a complete read still reaches the formula

#### Scenario: Check membership before loading a value at the input limit

- **GIVEN** the integer `x` equals `1` and reading it uses the last available byte
- **WHEN** a formula checks `'x' in node.properties` and reads `node.properties.x` in either order
- **THEN** both orders succeed with the same dependencies and input cost
- **AND** completing the map replaces any earlier membership charge for each key

#### Scenario: Count a property map inside a loop

- **GIVEN** a new heading inherits 140 integer properties and a required Boolean formula
- **WHEN** the formula evaluates `node.properties.all(k, size(k) < size(node.properties))`
- **THEN** creation preview completes within the execution budget
- **AND** the guest completes the map once during evaluation

### Requirement: Expose native entities

Ardent SHALL bind arguments and lookups to native CEL structs and report unknown entity names. Equality and list
membership SHALL compare named declarations by type and qualified name without loading values. They SHALL compare nodes
by their identity within one evaluation without reading fields, properties or views. Maps and lists SHALL preserve
references, including mixed declaration kinds.

#### Scenario: Compare a direct child with a descendant

- **GIVEN** a heading has two children with the same name and one has an invalid property
- **WHEN** a deletion precondition checks `children.all(c, c in descendants)`
- **THEN** the check succeeds even if the two collections expose different property values
- **AND** `children[0] != children[1]` is true
- **AND** comparing the receiver with its alias using `node == entity` reads no properties

#### Scenario: Check one rule on a tag and a node

- **GIVEN** a node inherits a rule from a tag
- **WHEN** Ardent runs the rule on each receiver
- **THEN** `type(entity)` is `ardent.Tag` on the tag and `ardent.Node` on the node
- **AND** `entity.properties` contains the effective values of the receiver under review

#### Scenario: Compare the tag under review with its declaration

- **GIVEN** `#review` has an effective count of -1
- **WHEN** its rule checks `entity != tag("review") || entity.properties.count >= 0`
- **THEN** the rule fails because both objects identify the same tag
- **AND** `entity in [tag("review")]` is true even if an unrelated property has failed
- **AND** a tag with a different qualified name and an action named `review` both compare unequal to the receiver

#### Scenario: An unrelated property has a large value

- **GIVEN** a rule compares `entity` with `tag("review")` and never selects a property
- **WHEN** a note on `#review` would exceed the input limit if sent under both names
- **THEN** the comparison succeeds without sending the note
- **AND** the rule permits renaming the note
- **AND** the same holds for `tag("review") in [entity].filter(t, t.name == "review")` and
  `entity in [tag("review"), action("delete-node")]`
- **AND** a filter that reads the note requests the selected value

#### Scenario: Select a tag through a map

- **GIVEN** a rule on `#review` compares `tag('review') in {'tags':[entity]}.tags`
- **WHEN** another property would exceed the input limit if sent under both names
- **THEN** the comparison succeeds without sending the property
- **AND** `entity in {'tags':[tag('review'), action('delete-node')]}.tags` also succeeds

#### Scenario: Check each child's local value before deletion

- **GIVEN** a parent has local priority 3 and a child has local priority 4
- **WHEN** a deletion precondition checks
  `children.all(c, !('self.priority' in c.properties) || c.properties['self.priority'] < 4)`
- **THEN** preview and execution both refuse deletion and preserve the source
- **AND** the same check on `descendants` uses the local declaration on each descendant
- **AND** a failed child priority formula fails the check while a missing key passes

#### Scenario: Compare a property argument

- **WHEN** a precondition checks `arguments.property != property(task.count) || arguments.value >= 0`
- **THEN** a negative count fails on `task.count` and passes on `review.count`

#### Scenario: Check the proposed tags before saving

- **GIVEN** a set-property precondition rejects `tag("special") in arguments.value` on `system.root.tags`
- **WHEN** a reader assigns `#special`
- **THEN** the rule sees a list of native tags and Ardent preserves the previous assignment
- **WHEN** the reader assigns an allowed tag instead
- **THEN** Ardent saves the accepted list
- **AND** a String argument with the same spelling remains a String

#### Scenario: A loop variable has the same name as a tag

- **GIVEN** a loop binds a variable named `task`
- **WHEN** a rule compares `arguments.property` with `property(.task.count)` inside that loop
- **THEN** the lookup identifies the declaration `task.count`
- **AND** the unqualified root in `task.count` still refers to the loop variable

#### Scenario: Compare a large integer with a floating-point limit

- **GIVEN** a Number formula produces the integer 9007199254740993
- **WHEN** a deletion precondition requires the result to be at most 9007199254740992.0
- **THEN** the comparison fails and Ardent preserves the node

#### Scenario: Read an Integer by name and by key

- **GIVEN** `count` is an Integer
- **WHEN** a formula compares `node.properties.count` or `node.properties['count']` with `9223372036854775808u`
- **THEN** both forms compile and agree below, at and above that limit
- **AND** for a count of 5, both forms give 2.5 when divided by `2.0` and 6 when added to `1u`
- **AND** the remainder operator rejects a floating-point operand

#### Scenario: Negate an unsigned integer

- **WHEN** a formula negates `9223372036854775808u` directly or through `dyn()`
- **THEN** both forms return the signed integer -9223372036854775808
- **AND** negating `9223372036854775809u` reports overflow only when CEL executes that operation

#### Scenario: Check a dynamic read when its value becomes known

- **GIVEN** an invariant uses `node.properties[node.name] > 0` with a key known only at execution
- **WHEN** the selected value is a String that cannot be compared to an Integer
- **THEN** Ardent reports the invariant failure and preserves the edit
- **AND** a valid optional guard can still handle an absent property

#### Scenario: Keep the inputs of existing computed declarations

- **WHEN** the bundled checkbox counter compares `utils.checkbox.is-checked` with the text `'true'`
- **THEN** the declaration remains valid and the counter counts checked children
- **AND** an inline formula or rule reading the same Boolean property receives a Boolean

### Requirement: Recheck expressions when their meaning changes

Ardent SHALL reuse a compiled program only while the expression, declaring scope, visible declarations, allowed inputs,
action and provider signatures, expected result and language environment remain compatible. A failed or incomplete check
SHALL never authorize evaluation or a write. Each precondition check SHALL use current inputs.

#### Scenario: Reuse the text in two scopes

- **GIVEN** `#issue` declares an Integer `score` and its descendant `#review` declares a String `score`
- **WHEN** both declare `node.properties.score + 1` for an Integer result
- **THEN** only the second declaration has a type error, in either load order
- **AND** changing the second expression to `node.properties['issue.score'] + 1` restores the valid calculation

#### Scenario: Change a signature without editing a rule

- **WHEN** a provider changes a function used in a numeric comparison from Integer to String, or an action makes the
  same change to an argument
- **THEN** Ardent reports the type error before the next invocation even if the earlier rule passed
- **AND** restoring the original signature removes that error without a formula edit

#### Scenario: Reuse a property expression as a rule

- **WHEN** a reader uses the valid optional String formula `node.name` as a conditional template predicate or a rule
- **THEN** Ardent rejects that use because it requires a Boolean

#### Scenario: Discovery skips a branch that would need an answer

- **GIVEN** a precondition checks `node.name != "Locked" && arguments.value != ""`
- **WHEN** a reader lists actions on a node named `Locked` before supplying a value
- **THEN** Ardent explains that the rule blocks the edit without asking for a value

#### Scenario: Discovery defers a missing answer

- **GIVEN** a precondition checks the proposed value for `task.count` and that value is still unanswered
- **WHEN** a reader discovers the action
- **THEN** Ardent can defer the comparison after it checks the declaration
- **WHEN** a caller requests execution with the answer still missing or supplies a value that fails the check
- **THEN** Ardent rejects the action before writing even if discovery offered it

## RENAMED Requirements

- FROM: `### Requirement: Check the inputs of required formulas at declaration time`
- TO: `### Requirement: Check required formula results on each receiver`

## MODIFIED Requirements

### Requirement: Check required formula results on each receiver

Ardent SHALL check the declaration in its scope. It SHALL allow guarded optional inputs and check the effective result
on each actual receiver. A failed calculation SHALL preserve its formula, receiver and local inputs.

#### Scenario: An inherited calculation becomes required

- **GIVEN** `#task.task` declares optional start and due dates and the due date formula reads the start date
- **WHEN** `#task.recurring` requires only the due date
- **THEN** the start date stays optional and Ardent checks each recurring task's effective due date
- **AND** an unread start date creates no requirement

#### Scenario: Change a formula or weaken its inputs

- **GIVEN** required `total` reads required `subtotal`
- **WHEN** a reader changes the formula for `subtotal` to use an optional discount on one branch
- **THEN** Ardent saves the expression and checks results on the affected receivers
- **AND** a missing discount leaves both calculations valid on a receiver that skips that branch

#### Scenario: Distinguish the local input from a dependency

- **WHEN** a required property uses `this.value`, `replace(this)` or `union(this)`
- **THEN** reading its own contribution creates no cycle
- **AND** an effective read that forms a cycle reports an error on the affected receiver

#### Scenario: A property read cannot be checked

- **WHEN** a formula selects a key at runtime or reads a field on the first child
- **THEN** Ardent checks the selected result when the formula runs
- **AND** a failed read leaves the required result invalid and the expression editable

#### Scenario: Create a node with a failed calculation

- **WHEN** a reader supplies the construction inputs and a required formula divides by zero
- **THEN** Ardent creates the node, asks no domain questions and reports the failed result on that node

### Requirement: Report an unsatisfied calculation without substituting a default

An error, absence, empty text or an empty list SHALL leave a required calculation unsatisfied. Ardent SHALL distinguish
a failure from successful absence and preserve the cause. It SHALL NOT substitute a default or a stale result.

#### Scenario: Valid inputs do not guarantee a result

- **WHEN** a required calculation returns `null` for one input or divides by zero for another
- **THEN** the Inspector identifies the unsatisfied requirement in both cases and reports an evaluation error only for
  the division
- **AND** the error outline lists each affected property once and no local replacement is written

#### Scenario: Repair a required property

- **WHEN** a reader saves a broken required formula and later corrects it
- **THEN** the error remains visible until repair and the corrected result replaces it

### Requirement: Report failed calculations

Ardent SHALL enforce a finite work limit during compilation and evaluation. On invalid syntax, an evaluation error, an
unsupported result or exhaustion of the limit, the browser SHALL identify the failed property and the reason. It SHALL
omit the failed result for that node and keep independent successful properties available.

#### Scenario: Invalidate a previously valid count

- **WHEN** an external edit replaces a working formula with invalid CEL, a type error or an unguarded read of an absent
  field
- **THEN** the browser names the property, reports the error and removes its previous value

#### Scenario: A provider fails during refresh

- **WHEN** the browser cannot read a previously valid stored deadline file
- **THEN** it reports the error for the count that reads stored fields and omits that value
- **AND** the checkbox-only counts and their progress name remain available

#### Scenario: A branch skips a failed view

- **WHEN** a formula selects a branch that never reads an unreadable view
- **THEN** the file error remains visible and the formula returns the selected value

#### Scenario: A branch skips unavailable properties

- **GIVEN** an unreadable tag view prevents Ardent from resolving a node's properties
- **WHEN** a formula selects a branch that only reads the node's name
- **THEN** the formula can return that name
- **AND** a lookup, presence test or iteration over the affected property map reports the view error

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

#### Scenario: Save an invalid property formula

- **WHEN** the reader tries to save a known type error over a working formula in the Inspector
- **THEN** Ardent reports the error and keeps the edited formula and marks the result invalid

#### Scenario: Exhaust the budget while checking a rule

- **WHEN** Ardent cannot finish checking a precondition within its limits
- **THEN** it identifies the rule and the limit and blocks execution without invoking the action
- **AND** independent calculations remain available

### Requirement: Require an affirmative Boolean result

Only Boolean true SHALL satisfy a rule. A failed invariant SHALL produce a diagnostic. A failed or invalid precondition
SHALL block its action. Ardent SHALL never execute a rejected expression.

#### Scenario: Repair a rule

- **WHEN** a project invariant returns a String
- **THEN** the reader can reopen and edit the rule and unrelated actions still work

#### Scenario: Reject an invalid rule before the first invocation

- **WHEN** a precondition calls an unknown function on `arguments.value` or returns `node.name` as its result
- **THEN** Ardent reports the error, keeps the project rule editable and blocks the affected action while the rule is
  invalid

#### Scenario: Distinguish invalid results from a failed condition

- **WHEN** the rule yields `false`, `null`, the String `"true"` or a division error
- **THEN** each check fails and the reader can distinguish the condition, missing result, wrong type and error
- **AND** an ordinary optional property formula returning `null` still leaves the property unset

#### Scenario: Reject effects and bound work

- **WHEN** a rule calls an action operation or exceeds its evaluation limit
- **THEN** Ardent reports the declaration error or limit and invokes no effect
- **AND** independent properties remain available for inspection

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
- **AND** an invariant that reads the clock or an action argument produces a declaration error
- **AND** a reader can save and repair that project rule
