## ADDED Requirements

### Requirement: Inherit deletion from the root tag

`#root` SHALL grant `delete-node` on the selected node and its descendants as one unit. Every node type SHALL inherit
that declaration. Discovery SHALL offer it once when the owning format supports deletion on the selected node and the
action is enabled there. Disabling it on a node SHALL restrict direct deletion of that node.

#### Scenario: Inspect an inherited grant

- **WHEN** a reader inspects the actions of a Rust impl or a Markdown heading that supports deletion
- **THEN** the inspector identifies `#root` as the declaring tag for `delete-node` and shows its subtree scope without a
  project tag assignment

#### Scenario: Disable a method while its impl remains eligible

- **WHEN** the reader disables deletion on a method
- **THEN** both callers lose the offer on that method and direct submission there fails
- **AND** deleting its eligible enclosing impl still removes the method with the rest of the impl

## MODIFIED Requirements

### Requirement: Resolve source action permissions

A node's type, additional tags and their bases SHALL contribute action grants. A create grant names one child type. A
`set-property` grant names one property on its declaring type. Ardent SHALL offer a granted action once when the active
format plugin supports it for the target and it is enabled on that instance. An empty child SHALL support an action only
when the plugin can identify its source edit location.

#### Scenario: Two tags grant the same action

- **WHEN** an inherent impl and an additional tag on that node both grant `create-node rust.fn`
- **THEN** discovery lists a single action with the Rust plugin's name argument

#### Scenario: A grant reaches an unsupported parent

- **WHEN** a caller assigns a project tag granting `create-node rust.fn` to a trait impl or a source-free derived child
- **THEN** the node offers no such action and submitting it directly preserves the source

#### Scenario: Return child with no written type

- **WHEN** a reader looks for a return child on a function with no annotation
- **THEN** the function has no such child or child-level grant

#### Scenario: Function with no written return type

- **WHEN** a function has no return annotation and the Rust plugin can locate its insertion point
- **THEN** the function offers `set-property return-type` through the grant on `rust.fn`
- **AND** a same-named property from an unrelated tag gains no permission
