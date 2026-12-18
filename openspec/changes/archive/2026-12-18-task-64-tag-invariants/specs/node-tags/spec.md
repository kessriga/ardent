# Spec Delta

## MODIFIED Requirements

### Requirement: Built-in tag hierarchy

`#system.root` SHALL have no base and declare `commands` as a command reference list. `#system.tag` has base
`#system.root` and declares `color`, `actions`, `children`, `requires` and `invariants`. Format mixins, `#system.node`,
`#system.action`, `#system.command`, `#system.argument`, `#system.type`, `#system.rule` and `#system.property` have base
`#system.tag`. Structural types, including files, have base `#system.node`. Ardent SHALL follow every `base` and `tags`
path to `#system.root`.

#### Scenario: Validate a project tag declaration

- **WHEN** a project declares `urgent` with the default base and a valid color
- **THEN** it can label a node, while the definitions of `system.root`, `system.tag` and `markdown.checkbox` require no
  color value
- **AND** a node carrying `urgent` uses that tag's color for its suffix without acquiring a color value of its own

#### Scenario: Reject an invalid hierarchy

- **WHEN** a project redefines a reserved tag, references an unknown base or prototype, introduces a cycle through base
  or tags, or supplies an invalid color
- **THEN** Ardent identifies the offending declaration and reason and preserves the authored YAML

### Requirement: Resolve property and action values from their declarations

The host SHALL define property and action values only on `#system.root`, `#system.node`, `#system.action`,
`#system.command`, `#system.property`, `#system.argument`, `#system.type`, `#system.rule` and `#system.tag`. Plugins and
project configuration SHALL supply all other domain values. For inheritable values, the Inspector SHALL follow `base`
and all `tags` transitively. A value SHALL stay unset unless a declaration or instance supplies it.

#### Scenario: Inspect a plugin type with an unset property

- **WHEN** a plugin declares a property with the default value inheritance policy and neither the node, its base nor its
  tags supply a value
- **THEN** the inspector shows the declared property with an empty value
- **AND** if the project later supplies a value through an inherited tag, the same row shows that value

## ADDED Requirements

### Requirement: Declare rules as entities

Each rule SHALL have base `#system.rule`, inherit `name` and `description` and require `⁘system.rule.formula` of type
Formula and `⁘system.rule.message` of type String. The declaring owner and local name SHALL identify a rule. For a
precondition the owner includes the action on which the rule is declared. The intrinsic defaults SHALL be absence for
`Rule` and an empty list for `List<Rule>`.

#### Scenario: Inspect two rules with the same name

- **WHEN** two tags each contribute an invariant named `progress`
- **THEN** the Inspector lists two rules with their respective owners, formulas and messages
- **AND** a duplicate name on the same owner fails without replacing the first rule

### Requirement: Retain every inherited rule

`⁘system.tag.invariants` and `⁘system.action.preconditions` SHALL each have type `List<Rule>` and the fixed, read-only
formula `union(this)`. Ardent SHALL combine contributions through `base` and every entry in `tags` in prototype order.
Each distinct rule SHALL apply once. All applicable rules must pass.

#### Scenario: Reach a shared ancestor twice

- **GIVEN** a base and an assigned tag both inherit the same invariant and the same action precondition
- **WHEN** the reader removes both local contributions on the descendant
- **THEN** the ancestor's rules still appear once each and still apply
- **AND** replacing, clearing or overriding either list formula fails

#### Scenario: Strengthen an inherited action

- **GIVEN** `#task.task` grants `@task.markDone` with a precondition and `#task.recurring` derives from it
- **WHEN** `#task.recurring` adds a period check to that action and another assigned tag also grants it
- **THEN** one action retains its identity, arguments, call and grantors, and requires both checks
- **AND** a one-off task retains only the original check

### Requirement: Validate the complete result of an edit

Before saving a creation, assignment or edit, Ardent SHALL check every effective invariant on each affected entity
against the final proposed values. This includes inheritors and receivers whose inputs change through formulas, children
or descendants. A failed check SHALL preserve the previous data and identify the rule, target and reason.

#### Scenario: Change a shared frequency

- **GIVEN** an active task has completed two of three repetitions and inherits its frequency
- **WHEN** a reader lowers the provider's frequency to two
- **THEN** Ardent names the failing task and rule and leaves the provider and all inheritors unchanged
- **AND** a local edit to two on that task fails with the same explanation

#### Scenario: Change several fields in one action

- **WHEN** one granted action sets the count to three and marks the task complete
- **THEN** a rule requiring the count to stay below the frequency while active accepts the complete result
- **AND** a rejected result saves neither field

#### Scenario: Create or assign with required inputs

- **WHEN** the reader completes a draft with individually valid values that together violate a rule
- **THEN** the reader can correct the draft and no creation, tag assignment or supplied value has been saved

#### Scenario: Change a descendant read by a rule

- **WHEN** moving a child would violate a rule on the former parent or an ancestor of the destination
- **THEN** Ardent identifies the affected parent or ancestor and preserves both subtrees and their view entries
