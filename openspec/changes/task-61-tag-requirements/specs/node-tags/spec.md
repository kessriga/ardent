# Spec Delta

## MODIFIED Requirements

### Requirement: Resolve required declarations on a prospective node

Completed nodes SHALL satisfy each effective property requirement, required tag application and required descendant
recursively. Tag applications retain their contextual Boolean `required`. Valid local, intrinsic, inherited, named child
and derived values SHALL count. A suggested property or type default alone SHALL leave a missing input outstanding.
Requirements SHALL grant no permission to edit or create.

#### Scenario: Inherit a required name

- **WHEN** a node inherits `system.root.name`
- **THEN** it inherits the requirement for a name
- **AND** a named Rust function still requires a written identifier, while the format supplies a tuple field's name

#### Scenario: Require a tag in a particular context

- **WHEN** one declaration requires an applied tag whose property lacks a required value
- **THEN** preview includes that property on the affected draft node
- **AND** a different declaration can use the same tag optionally

## ADDED Requirements

### Requirement: Declare property requirements on a tag

`#system.tag` SHALL declare `⁘system.tag.requires` as a list of Property references with the read-only formula
`union(this)`. Each contributor SHALL name only local or inherited properties available on that tag by qualified name.
Resolution SHALL retain every declaring tag for each distinct property through `base` and `tags`. Property declarations
SHALL no longer expose `⁘system.property.required`.

#### Scenario: Require an inherited date in one context

- **GIVEN** `#task.task` declares `⁘task.task.due` and `#task.recurring` derives from it and requires that date
- **WHEN** a reader compares nodes carrying each tag
- **THEN** only the recurring task needs a date and both use the same declaration
- **AND** an unrelated property also named `due` cannot satisfy the requirement

#### Scenario: Retain every contributor

- **GIVEN** a base and another tag both require the same property and two paths lead to that base
- **WHEN** a descendant removes its own requirement
- **THEN** the effective list still contains the property once and identifies both remaining contributors
- **WHEN** a reader tries to clear, replace or override the formula on `requires`
- **THEN** Ardent rejects the change and keeps the union

#### Scenario: Reject an unavailable reference

- **WHEN** a tag names a missing property or loses the last path to a property it still requires
- **THEN** the diagnostic names the tag and qualified property and Ardent preserves the prior declarations

#### Scenario: Combine provider and project requirements

- **WHEN** a project extends `#rust.field` with a required local review property
- **THEN** field creation still requires the built-in name and the format plugin's declared type alongside the review
  property
- **AND** action arguments, tag applications and composite fields retain their own required flags

### Requirement: Preserve values as requirements change

A required property SHALL have a valid effective value. Absence, empty Strings and empty Lists SHALL fail the existing
required checks. Valid zero and false SHALL count. Ardent SHALL prevent clearing a required value and allow a restore
only if the resulting value satisfies the requirement. Removing the last requirement SHALL preserve the current value
and allow ordinary clearing where writable.

#### Scenario: Restore a required value

- **WHEN** restoring an override would reveal a valid inherited priority of zero
- **THEN** the restore succeeds and the priority follows its provider
- **WHEN** restoring a different required property would leave it absent
- **THEN** Ardent refuses that restore and preserves the override

#### Scenario: Lift the last requirement

- **WHEN** a node keeps the task tag and loses the last requirement for its due date
- **THEN** the date survives sync and reopen and the reader can now clear it
