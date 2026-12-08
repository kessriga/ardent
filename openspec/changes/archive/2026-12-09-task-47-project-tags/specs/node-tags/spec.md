# Node tags delta

## MODIFIED Requirements

### Requirement: Type and additional tags

Every source node SHALL have one immutable type supplied by its format plugin. A child supplied solely by a project tag
SHALL have the built-in type `system.node`. Both kinds of node MAY carry additional tags chosen from the resolved
catalog. The type and additional tags supply property and child definitions. Applying a tag SHALL preserve the receiving
node’s type, path, label, kind and fingerprint.

#### Scenario: Two checkboxes share a type

- **WHEN** a reader inspects two checkbox siblings and only the second carries `urgent` and `review`
- **THEN** each has type `markdown.checkbox` and its own checkbox state, and only the second has the two extra tags
- **AND** a stored assignment attempting to replace the type produces a diagnostic and leaves the plugin type in effect

#### Scenario: Assign a qualified plugin tag

- **WHEN** a reader adds an existing plugin tag to a node with another direct assignment
- **THEN** the node retains both assignments and its original type after reopening. Its source bytes and the plugin's
  declaration stay intact.

### Requirement: Built-in tag hierarchy

`#system.root` SHALL have no type. Its direct subtype is `#system.tag`, which declares `system.tag.color`,
`system.tag.actions` and `system.tag.children`. Format mixins, `#system.node`, `#system.action`, `#system.argument` and
`#system.property` have type `#system.tag`. Structural format types, including file types, have type `#system.node`.
Resolution SHALL follow the type and all contributing `tags`. Every inheritance path SHALL end at `#system.root`.

#### Scenario: Validate a project tag declaration

- **WHEN** a project declares `urgent` with the default type and a valid color
- **THEN** it can label a node, while the definitions of `system.root`, `system.tag` and `markdown.checkbox` require no
  color value
- **AND** a node carrying `urgent` uses that tag's color for its suffix without acquiring a color value of its own

#### Scenario: Reject an invalid hierarchy

- **WHEN** a project redefines a reserved tag, references an unknown type or prototype, introduces a cycle through type
  or tags, or supplies an invalid color
- **THEN** Ardent identifies the offending declaration and reason and preserves the authored YAML

## ADDED Requirements

### Requirement: Choose the type of a project tag

A project tag SHALL have one type. The reader MAY choose any existing tag as its type. Omitting the type selects
`#system.tag`. A project tag MAY omit its color and list additional contributing prototypes in `tags`.

#### Scenario: Create a project hierarchy

- **WHEN** a reader creates `#bug` with type `#issue`, which declares a required `severity` with no default
- **THEN** creation requests that value, the reader can inspect it after reopening, and the type link opens `#issue`
- **AND** a different new tag may choose a structural type such as `#markdown.checkbox` or the built-in `#system.root`

### Requirement: Reserve the system tag namespace

Ardent SHALL reserve the `system` namespace and allow project tags to use the six short names independently. Built-in
member IDs SHALL use their full owner ID. A project migration SHALL rewrite references to the old built-ins while
preserving unrelated text.

#### Scenario: Reuse the short name

- **WHEN** a reader defines a project tag called `node` after migrating an existing project
- **THEN** `#node` identifies that project tag and all migrated references to the built-in still identify `#system.node`

### Requirement: Rename a project tag by identity

Renaming a project tag SHALL preserve all project-owned typed references to it, its declarations and their saved values.
Ardent SHALL reject a conflicting or invalid name before changing any data.

#### Scenario: Follow a renamed tag after reopening

- **GIVEN** `#bug` has type `#issue`, a node carries `#issue` with `issue.priority = 3`, and another node has a saved
  priority hidden after detaching `#issue`
- **WHEN** the reader renames `#issue` to `#ticket` and reopens
- **THEN** the type and assignment now name `#ticket`, the priority is still 3, and reassigning `#ticket` on the second
  node reveals its saved priority
- **AND** typed Tag values follow the rename. Unrelated declarations and literal String values containing `issue` keep
  their values.

### Requirement: Confirm deletion and retire a project tag

Before deleting a project tag, Ardent SHALL show how many other places use it and ask for confirmation, including when
the count is zero. Confirmation SHALL remove the definition, unlink its uses, and retire stored values owned by its
declarations, including hidden values. Each entity that directly names the deleted tag as its type SHALL receive type
`#system.tag`. A later tag with the same name SHALL start fresh. Removing only a node assignment SHALL retain the
existing reapplication behavior.

#### Scenario: Delete a base and keep the rest of the hierarchy

- **GIVEN** the only uses of `#issue` are one node assignment and the type of `#bug`, and `#defect` has type `#bug`
- **WHEN** the reader requests deletion of `#issue`
- **THEN** the prompt reports two places, and cancellation preserves both
- **WHEN** the reader confirms that deletion
- **THEN** the assignment disappears, `#bug.type` becomes `#system.tag`, and `#defect.type` remains `#bug` after
  reopening

#### Scenario: Reuse the name after deletion

- **GIVEN** a node previously stored `issue.priority = 3` and later detached the tag, and another declaration owns a
  distinct priority
- **WHEN** the reader confirms deletion, recreates `#issue` with an integer priority and assigns it to the node
- **THEN** the old 3 does not return and the other declaration's value survives
- **AND** sync and reopening preserve this result
