## MODIFIED Requirements

### Requirement: Validate declared types and allowed values

Readers SHALL be able to constrain a property to fixed typed options or restrict reference choices by tag. Reference
choices SHALL use the target's effective type and tags, including inherited tags. The picker and the save operation
SHALL enforce the same restriction against current project data.

#### Scenario: Choose from fixed options

- **WHEN** a reader declares a string property with the options `todo` and `done` and reopens the project
- **THEN** the editor offers those choices in declaration order and an attempt to store `later` preserves the old value

#### Scenario: Restrict a reference by the target's tag

- **WHEN** a reference declaration restricts its targets to `review`, and candidates carry `review` directly, inherit it
  through another tag, or have no path to it
- **THEN** the first two targets are eligible and the unrelated target is excluded
- **AND** saving a candidate that has since lost its qualifying tag fails without changing stored data

#### Scenario: Save against an obsolete owner or declaration

- **WHEN** another session declares the same name on the same owner, closes the owner to additions, or removes the
  targeted node before a draft is saved
- **THEN** Ardent rejects the stale addition, identifies the conflict and preserves the other session's edits

## ADDED Requirements

### Requirement: Preserve formula ownership in property declarations

Detailed project and node-local declarations SHALL distinguish an omitted `formula` (inherit), a CEL expression string
(override) and YAML `formula: null` (explicitly clear). An empty expression SHALL be invalid. A formula change SHALL
affect only its declaration. Ardent SHALL keep schema 1 and preserve unrelated data. Opening a project SHALL NOT rewrite
declarations.

#### Scenario: Change a list formula and reopen

- **GIVEN** a project declares `labels` with `formula: "union(this)"` and an inheritor stores `[b, c]`
- **WHEN** a reader saves `replace(this)`, syncs and reopens
- **THEN** the inheritor still stores `[b, c]` and displays only that list
- **AND** restoring `union(this)` makes ancestor contributions visible again without copying them into the view

#### Scenario: Clear and restore a formula

- **WHEN** a reader clears the formula of a project property and a node-local property and reopens
- **THEN** both declarations store `formula: null` and their local values are unchanged
- **WHEN** the reader restores each formula and reopens
- **THEN** each declaration omits the override and inherits the formula of its property prototype

#### Scenario: Distinguish a cleared formula from an absent result

- **GIVEN** a property stores 4 locally
- **WHEN** a reader saves `formula: "null"` and reopens
- **THEN** the expression evaluates successfully and the property is unset
- **WHEN** the reader saves `formula: null` and reopens
- **THEN** the formula is absent and the property shows the original 4

### Requirement: Read declarations from before formula inheritance

Ardent SHALL read legacy `inherit-value: false` as a cleared formula and true or omission on an ordinary property as
inherited replacement. It SHALL preserve existing computed expressions, templates and explicit ownership. Saving a
migrated declaration SHALL use the formula representation. Ardent SHALL reject conflicting declarations by qualified
name and preserve the original files.

#### Scenario: Open a mixed project

- **WHEN** a reader opens a project with an ordinary shorthand property, a Boolean inheritance setting in a node-local
  declaration and a property supplied by an existing `computed` expression
- **THEN** the shorthand property follows its provider and the node-local setting retains its meaning
- **AND** the existing expression still evaluates against the receiving node
- **AND** a previously detached receiver retains its own value or explicit absence

#### Scenario: Migrate a property prototype

- **WHEN** a project property prototype uses the old `system.property.inherit-value` field set to false
- **THEN** its formula is explicitly absent and a property copied from it keeps that setting
- **AND** editing the declaration does not recreate the retired Boolean setting

#### Scenario: Reject ambiguous input

- **WHEN** the same declaration specifies both `formula` and `inherit-value` or supplies two competing expressions for
  the same property on the same owner
- **THEN** Ardent names the declaration and conflicting settings without choosing one silently

### Requirement: Preserve local contributions across formula evaluation and restoration

Ardent SHALL store local values in `fields` and explicit local absence in `owned-empty` where these records apply.
Evaluating a formula SHALL NOT write either. Restoring a value SHALL remove its local field or absence marker without
changing the declaration, other fields or the provider. The distinction SHALL survive sync, anchor reconciliation, cache
rebuild and reopen.

#### Scenario: Clear, restore and follow a provider

- **GIVEN** a tag and a node each inherit an optional priority of 3 through `replace(this)`
- **WHEN** both clear the priority, the provider changes to 5 and the reader syncs and reopens
- **THEN** both still have an absence marker and neither displays 5
- **WHEN** one stores zero and both use `@restore-value` before a cache rebuild and reopen
- **THEN** both display 5 and neither stores the priority key in `fields` or `owned-empty`
- **AND** later provider edits reach both receivers

#### Scenario: Preserve the input of an absent result

- **WHEN** a formula returns `null` for a stored zero and the reader syncs and reopens
- **THEN** the field still contains zero, no absence marker was added and the effective property is unset
