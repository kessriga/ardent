# Argument inspection and entry

## MODIFIED Requirements

### Requirement: Inspect properties by contributor

The viewer SHALL show root values first, then group rows by contributor under labelled, nonselectable dotted dividers.
Readers SHALL be able to unfold nonempty child and action lists. The contributor section and expanded type or assigned
tag SHALL show the same grants. Every choice, including a disabled one, SHALL show its target, arguments and declaring
tags. The `arguments` row SHALL list names in order and unfold to show their available details.

#### Scenario: Inspect a reviewed Rust function

- **WHEN** a reader inspects `fn observe` with type `rust.fn` and an assigned `review` tag derived from `issue`
- **THEN** its root name and type precede the divider for `#rust.fn`, followed by the divider for `#review`
- **AND** the review group includes both `issue.priority` and `review.priority`
- **AND** the first and last groups have no outside divider

#### Scenario: Inspect the method’s available actions

- **WHEN** the reader expands the trait method’s actions
- **THEN** the allowed properties of `set-property` show `return-type` enabled and `visibility` disabled
- **AND** expanding `type: #rust.fn → actions` on that method also shows both grants, their arguments and each action’s
  enabled value for the method
- **AND** each argument row shows its name and available description. Inspecting that argument shows its required flag,
  value type and applicable constraint
- **AND** expanding its children reveals the actual parameter list and body

### Requirement: Follow an action or an allowed reference in the property viewer

In the property viewer, the inspect command (default `p`) SHALL open the selected action or argument's properties.
Inspecting a reference under an argument's `allowed-values` SHALL open the referenced tag or property declaration.
Closing each viewer SHALL restore the invoking row and folds. Inspection SHALL leave source unchanged.

#### Scenario: Follow visibility through a function's action

- **WHEN** a reader presses `p` on `set-property`, opens the `property` argument's `allowed-values`, selects
  `visibility` and presses `p`
- **THEN** the viewer shows the declaration of `rust.vis-item.visibility`
- **AND** closing it selects `visibility` in the open list, and closing the action viewer selects `set-property`

#### Scenario: Follow the type of a permitted child

- **WHEN** the reader presses `p` on `rust.fn` in the `child-type` argument's allowed values on a Rust impl
- **THEN** the viewer opens the `#rust.fn` tag declaration and closing it returns to that choice
- **AND** this navigation opens no creation draft

## ADDED Requirements

### Requirement: Inspect the inputs of a chosen child type

The inspector SHALL show typed references in the selector's allowed values. Choosing an enabled child type in the action
picker SHALL resolve the creation signature for that parent. The inline form SHALL request only the trailing inputs in
signature order and make each available description and constraint accessible.

#### Scenario: Inspect a selector and choose a Rust function

- **WHEN** a reader inspects `@create-node → arguments → child-type` on an inline module
- **THEN** its type is `#argument`, its value type is Tag, and its allowed values include a reference to `#rust.fn`
- **WHEN** the reader chooses `rust.fn` in the action picker
- **THEN** the form asks only for `name`. Its argument description reads “The name of the function”. Inspection of the
  signature argument shows its required flag and value type.

#### Scenario: Create and edit a field in the outline

- **WHEN** the reader chooses field creation on a braced struct
- **THEN** the inline form focuses `name` and shows `declared-type` next. Submitting with an empty required input
  focuses that input and preserves the draft and source
- **WHEN** the reader supplies both values and submits
- **THEN** the outline selects the new field, where the reader can set its declared type at the refreshed revision
- **AND** on a tuple struct the same choice opens with only the type input
