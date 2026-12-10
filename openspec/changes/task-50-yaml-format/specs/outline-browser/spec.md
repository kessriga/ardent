# Outline browser

## MODIFIED Requirements

### Requirement: Display sibling positions

The ordinary outline label SHALL include the one-based dotted position for every sibling in a repeated label group
across all formats. A singleton's ordinary label SHALL be its original label. The browser SHALL display the ordinary
label when no presentation rule applies and supply that same text as `$label` in a configured name.

#### Scenario: Read a nested list

- **WHEN** the reader expands a two-item list whose first item contains a one-item list
- **THEN** the outer list shows `item.1` and `item.2`, and the inner list shows `item.1` through its list-item
  presentation
- **AND** selecting each row shows the source for its node path

#### Scenario: Read repeated names

- **WHEN** two sibling headings are named Install and another is named Usage
- **THEN** the outline displays `Install.1`, `Install.2`, and `Usage` with the default presentation

### Requirement: Browse tags in the outline

By default, `T` SHALL open the project's tag catalog in the outline pane. The outline SHALL show all available tags,
including unused tags, under foldable groups named for each namespace exactly as declared, with `project` for
unqualified project tags. Packages sharing a namespace SHALL share its group. Normal outline navigation and property
inspection SHALL work on the corresponding rows. The reader SHALL be able to return to the source outline.

#### Scenario: Browse two packages with the same namespace

- **WHEN** a reader opens Tags in a project with the Markdown format plugin, the markdown-task view plugin and an unused
  project tag
- **THEN** expanding `markdown` shows both `#markdown.checkbox` and `#markdown.task`, and expanding `project` shows the
  unused tag
- **AND** folding one group hides its rows while the other expanded groups remain visible

#### Scenario: Distinguish project properties and actions by type

- **WHEN** a reader unfolds `project`
- **THEN** a project tag whose type derives directly or indirectly from `#system.property` appears with `⁘`, one whose
  type derives from `#system.action` appears with `@`, and other project tags appear with `#`
- **AND** inspection, rename and delete resolve the selected tag by its full ID

#### Scenario: Sort entries inside a source group

- **WHEN** a reader unfolds a namespace group containing actions, properties and ordinary tags
- **THEN** the rows appear directly under the group, ordered by kind (actions, properties, tags) and then by full ID
  within each kind

#### Scenario: Unfold direct property declarations

- **WHEN** a reader unfolds a tag, property or action in the catalog
- **THEN** its children are exactly the properties declared on that entry, including additions from a project extension
- **AND** each child is a leaf whose property viewer opens the corresponding qualified declaration
- **AND** an entry with no direct declarations has no children, even if its prototypes supply properties

#### Scenario: Manage a definition using outline commands

- **WHEN** the reader presses `o` anywhere in the tag outline
- **THEN** `project` unfolds and the new tag draft appears after its last tag, in view
- **WHEN** the reader completes the required fields and confirms
- **THEN** the new tag appears under `project` even if no node carries it
- **WHEN** the reader presses `p` on `#review`
- **THEN** the property viewer title identifies `#review` with a single leading hash
- **WHEN** the reader opens its properties with `p` and adds a property using the existing declaration editor
- **THEN** nodes carrying the tag show that property
- **AND** the reader can edit the project tag's name and invoke deletion with `d`. Built-in and plugin declarations keep
  their supplied identities.

#### Scenario: Rename a project tag with the Vim editor

- **WHEN** the reader presses `e` on a project tag with the Vim editor enabled
- **THEN** the edit shows a vertical cursor at the insertion position

## ADDED Requirements

### Requirement: Select the effective presentation label

The browser SHALL honor existing exact-path name templates and otherwise use the resolved nonempty `system.node.label`.
An empty presentation SHALL show the ordinary outline label. Templates SHALL continue to expand the reserved `$label` as
the ordinary label. A failed child summary on a list item SHALL fall back to its item label and identify the failed
property in the inspector.

#### Scenario: Maintain an existing exact-path heading rule

- **WHEN** a heading inherits a presentation label and also has an explicit computed name of `$label [$count]` at its
  node path
- **THEN** the row uses its exact-path name and renders the ordinary heading label once
- **WHEN** the user removes that rule
- **THEN** the row uses its inherited presentation

#### Scenario: Clear the presentation

- **WHEN** the effective presentation is empty and the user has no exact-path name
- **THEN** the row shows the ordinary outline label and selecting it opens the same source

### Requirement: Identify settings by provider

Settings SHALL list `system` and configured plugin packages as the top-level rows. Each scope SHALL show its authored
YAML in source order within each provider, even in projects that do not track YAML. Selecting a source node SHALL
preview its original bytes and expose its properties and effective edit-action.

#### Scenario: Configure packages that share a namespace

- **WHEN** the reader opens the provider list with the `markdown` and `markdown-task` packages enabled
- **THEN** the list includes separate entries for `system`, `markdown` and `markdown-task`
- **AND** selecting either plugin identifies that package's settings

#### Scenario: Browse nested settings

- **WHEN** a reader opens settings with `formats.markdown.files` set to a list of patterns
- **THEN** the reader can unfold `markdown`, unfold `files` and select each pattern to preview its value
- **AND** folding all returns selection to `system` at the top level
- **AND** a package configured as an empty mapping has no child settings

#### Scenario: Cycle between settings scopes

- **WHEN** a reader presses `S` three times from the explorer or a source outline
- **THEN** the browser opens Project Settings, opens User Settings, then restores the original selection
- **AND** each scope lists only settings authored in that file
- **AND** both scopes keep the project explorer available with its usual layout, navigation and file updates
- **AND** opening a tracked file from the explorer leaves settings and opens its project outline
- **AND** Esc from either settings outline restores the original selection directly

#### Scenario: Edit settings through their YAML nodes

- **WHEN** a reader inspects a scalar with `p` and saves a permitted source edit
- **THEN** the single-file session validates the complete candidate configuration for the selected scope
- **AND** a valid edit updates that source file and refreshes the selected node without storing annotations
- **AND** a rejected edit preserves the original bytes and reports the validation error

#### Scenario: Open settings without a user configuration

- **WHEN** the optional user settings file is missing
- **THEN** User Settings shows the expected path and the reader can return without creating a file
