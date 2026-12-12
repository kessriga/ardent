## MODIFIED Requirements

### Requirement: Built-in tag hierarchy

`#system.root` SHALL have no base and SHALL declare `commands` as a list of command references. Its direct descendant is
`#system.tag`, which declares `system.tag.color`, `system.tag.actions` and `system.tag.children`. Format mixins,
`#system.node`, `#system.action`, `#system.command`, `#system.argument`, `#system.type` and `#system.property` have base
`#system.tag`. Structural format types, including file types, have base `#system.node`. Resolution SHALL follow the base
and all contributing `tags`. Every inheritance path SHALL end at `#system.root`.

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
`#system.command`, `#system.property`, `#system.argument`, `#system.type` and `#system.tag`. Plugins and project
configuration SHALL supply all other domain values. The inspector SHALL follow the entity's `base` and every listed tag
transitively for values whose declarations permit value inheritance. An absent value SHALL stay unset unless a
declaration or instance supplies it.

#### Scenario: Inspect a plugin type with an unset property

- **WHEN** a plugin declares a property with the default value inheritance policy and neither the node, its base nor its
  tags supply a value
- **THEN** the inspector shows the declared property with an empty value
- **AND** if the project later supplies a value through an inherited tag, the same row shows that value

## ADDED Requirements

### Requirement: Inherit command references independently of action grants

Command entities SHALL inherit from `#system.command`. Ardent SHALL resolve `⁘system.root.commands` through the target's
base and tags, including transitive contributions. It SHALL offer each eligible command once per qualified ID. A
reference SHALL convey no permission to execute an action. Only Ardent and plugins SHALL supply executable commands.

#### Scenario: Inherit the same command twice

- **WHEN** a target inherits the same command through its base and an independent tag
- **THEN** the eligible command appears once
- **AND** disabling its required action prevents invocation even while the reference remains

#### Scenario: Distinguish a command from an action

- **WHEN** a reader inspects `>rust.rename` and `@rust.rename`
- **THEN** the command inherits from `#system.command` and the action inherits from `#system.action`
- **AND** a command reference cannot substitute for an action grant

### Requirement: Separate formulas from action calls

A `formula` SHALL have type `Formula` and evaluate pure CEL to a value. An action's `call` SHALL have type `Operation`
and describe a single registered effectful function call with arguments. Only execution of an authorized action SHALL
invoke that call. The function MAY return no value.

#### Scenario: Inspect and execute an action

- **WHEN** a reader inspects an action, requests a preview and cancels it
- **THEN** the reader can see its call and no effectful function runs
- **WHEN** a permitted action with a void result runs successfully
- **THEN** the caller receives a successful outcome without a fabricated value

#### Scenario: Reject effects in a formula and multiple calls in an operation

- **WHEN** a declaration invokes an effectful function from a formula or specifies two effectful calls in one operation
- **THEN** Ardent reports the invalid declaration and invokes neither effect
