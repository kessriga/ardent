## MODIFIED Requirements

### Requirement: Inspect properties by contributor

The inspector SHALL show every declared property, including empty ones. Root values SHALL stay unfolded without a
separator. Other inherited properties and formulas SHALL appear once under the first direct contributor, starting with
the base and then its tags in order. Local and view rows SHALL retain their groups. Only top-level groups SHALL have
selectable separators. Configurable bindings SHALL toggle one group (Tab) or all groups with separators (Shift+Tab).

#### Scenario: Inspect an action choice

- **WHEN** the reader views an action in the expanded actions property or the action menu
- **THEN** the row shows the action name followed by its description
- **AND** each choice, including disabled choices, shows its target, arguments and declaring tags
- **AND** the arguments row lists names in order and unfolds to show their available details

#### Scenario: Fold the selected property's group

- **WHEN** a reader selects `final` in the `#system.tag` group of the `#system.action` definition and presses Tab
- **THEN** the group’s properties disappear and `>` selects its separator, which reads `#system.tag...`
- **AND** pressing Tab on the folded separator reopens the group and keeps `>` on that separator
- **AND** pressing Tab on the open separator folds the group again and keeps the separator selected

#### Scenario: Navigate between groups

- **WHEN** the reader presses `j` or Down at the last property before a top-level separator
- **THEN** the cursor selects that separator and pressing `k` or Up returns to the preceding property

#### Scenario: Fold and unfold all groups

- **WHEN** the reader presses Shift+Tab with some groups unfolded and others folded
- **THEN** only the root values and folded separators remain at that level
- **AND** if folding hides the selection, `>` moves to the separator of the group that contained it
- **AND** pressing Shift+Tab again unfolds every group with a separator
- **AND** the root values stay visible through both keypresses

#### Scenario: Inspect a reviewed Rust function

- **WHEN** a reader inspects `fn observe` with base `rust.fn` and an assigned `review` tag derived from `issue`
- **THEN** both `issue.priority` and `review.priority` appear under the function's `#review` separator
- **AND** pressing `t` on the `#review` reference opens its definition with a separator for `#issue`
- **AND** unfolding that reference in place shows the same property values and order without separators

#### Scenario: Unfold an action in place

- **WHEN** a reader unfolds `actions` and then `@set-property`
- **THEN** the action row reads `@set-property: Sets a source property on a node.`
- **AND** the expanded rows include `system.tag.final` in the same order as opening the action with `p`
- **AND** the expansion and any further inline expansions show no separators

#### Scenario: Read a long description

- **WHEN** an action, argument or property declaration has a description that exceeds the width of its list row
- **THEN** the property viewer shows a single row ending in `...`, including after selection or expansion
- **AND** in the action menu, the preview ends at a word boundary with `…` and unfolding the entry reveals the full
  description with word wrapping
- **AND** in the action menu, Enter on `@delete-node` opens deletion confirmation from either fold state

#### Scenario: Inspect the method’s available actions

- **WHEN** the reader expands the trait method’s actions
- **THEN** the allowed properties of `set-property` show `return-type` enabled and `visibility` disabled
- **AND** expanding `base: #rust.fn → actions` shows the action declarations of the tag
- **AND** each argument row shows its name and available description. Inspecting that argument shows its required flag,
  value type and applicable constraint
- **AND** expanding the method's own children reveals its fixed parameter list and body

#### Scenario: Reach the declaring owner through an earlier tag

- **GIVEN** `#urgent` inherits `#issue`, which declares `issue.priority`
- **WHEN** a node lists `#urgent` before `#issue`
- **THEN** the Inspector shows `issue.priority` once under `#urgent`
- **WHEN** the reader lists `#issue` first
- **THEN** the row moves to `#issue` and still edits the same qualified property

#### Scenario: Inspect known declarations while a plugin loads

- **GIVEN** `#urgent` inherits `#issue` and another tag references an unresolved plugin through an optional tag
- **WHEN** a reader inspects a node that lists `#urgent` followed by that other tag
- **THEN** the Inspector keeps `issue.priority` under `#urgent` even if the node also lists `#issue` last

#### Scenario: Keep command references visible while a plugin loads

- **GIVEN** `build.compile` inherits `system.command` and references a plugin that has yet to load
- **AND** `build.release` inherits both `build.compile` and `system.action`
- **WHEN** a reader inspects either reference before or after the plugin loads
- **THEN** the Inspector shows `>build.compile` and `>build.release` respectively
- **AND** an unavailable required plugin still prevents Ardent from granting the action
