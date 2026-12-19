# Ardent Object Model

The Ardent Object Model (AOM) gives us a common vocabulary for discussing how Ardent represents data and how people and
agents work with it. This glossary describes the model as we intend it to work. See the [README](README.md#glossary) for
the vocabulary of source files and views, and [OpenSpec](openspec/specs/) for current behavior.

## Entity

An *entity* groups the properties that describe one concept. A particular Rust function and the concept of a Rust
function are both entities. Ardent uses a prototype model in which the same kind of entity can play the roles that other
languages assign to objects and classes.

## Property

A *property* is a named place in an entity that holds data, much like a field in a programming language. Each property
is itself an entity. What distinguishes it from other entities is that it has a *value* and a *value type*.

The *local value* is what the entity stores for the property. Reading the property returns its *effective value*. A
[formula](#formula) can calculate the effective value without changing the local value.

The Inspector can show a property directly by its local name, such as `name`. Everywhere else, write its
[qualified name](#qualified-name) with the prefix `⁘`, as in `⁘root.name`.

## Intrinsic property

Ardent supplies the value of an *intrinsic property* directly, without evaluating a formula. Every property has two
intrinsic properties.

- `⁘system.property.value` exposes the local value. Reading `value` again returns the same local value. The Inspector
  stops expanding at that row.
- `⁘system.property.formula` holds the expression that calculates the effective value. Ardent uses the
  [replacement rule](#value-inheritance) to look up this expression on the property and its prototypes. This lookup
  needs no formula of its own.

## Value type

A *value type* defines what a property can hold. Ardent supplies built-in types, and plugins can supply additional
types. Each implementation, whether in Rust or another plugin language, must follow the same interface for managing the
value's lifetime, accessing its data and representing it.

Each value type is an entity. Ardent's built-in and plugin types have base `#type`. A type's `property-base` names the
prototype for properties that hold its values. The default is `#property`. For example, `⁘issue.due` and
`⁘markdown.task.deadline` both have `type: #datetime.DateTime`. Their common base is `#datetime.date-property`, which
inherits from `#property`. Changing the type changes the base without changing the qualified name.

A *composite type* declares typed fields. For example, the `datetime` plugin defines `datetime.DateTime` with a required
`date` field and an optional `time` field. The [Rust model](crates/ardent-model/README.md) also lets a caller declare
fields at runtime. These declarations live in memory and add no project configuration syntax.

Value types inherit fields and constraints through `base` and ordered `tags`. A property accepts its declared type or a
type that inherits from it through any combination of those relationships. Only a value type can be a supertype.
Matching field names alone do not establish this relationship.

For example, `Employee` has base `Person` and tags `#Contactable` and `#Taxpayer`. All three are value types. Properties
declared with any of them accept an employee. The employee must satisfy all inherited constraints and its own. A
`Person` property keeps the prototype selected by `Person` and the value retains its `Employee` fields.

## Value

A *value* is an instance of a value type. An instance of a composite type is a *composite value*. For example, a
`datetime.DateTime` with `date` set to `2028-02-29` and `time` unset is a composite value.

Editing one field of an inherited composite replaces the entire value locally. If a ticket inherits Ada with employee ID
42 and changes the name to Eve, its value is Eve with ID 42. A later change of Ada's ID to 43 leaves the ticket
unchanged. Restoring inheritance gives the ticket Ada with ID 43.

## Default value

Every value type defines one fixed *intrinsic default*. A plugin defines the default for each type it supplies. Readers
cannot change a type's default. The default may be *absence*, which means the type supplies no value.

| Value type | Intrinsic default |
| --- | --- |
| Boolean | `false` |
| Integer, Number | `0` |
| String | `""` |
| List of any item type | `[]` |
| Range | `0..0` |
| Reference, Tag, Type, Node, NodePath, Property | Absence |
| Action, Argument, Command, Formula, Operation, Rule | Absence |
| Color, Value, Dyn, `datetime.DateTime` | Absence |

When Ardent needs a default, it uses the property's explicit default first. Otherwise it uses the type's intrinsic
default. Ardent rejects an invalid explicit default when the reader saves the declaration. For example, if
`⁘issue.priority` permits 1 through 10, the reader can specify 5 but cannot specify 20. Without an explicit default, the
declaration is still valid. Ardent checks the intrinsic zero when it needs a value and rejects it for this property.

Assigning a tag leaves missing optional properties unset, even if they have defaults. An explicit `false`, `0`, `""` or
`[]` is a value. Pressing `x` (`@unset-value`) on a writable optional property clears its local value without applying a
default. Changing a default affects future uses only. If the reader changes the priority default from 5 to 7, nodes that
received 5 keep it.

## Inheritance

*Inheritance* lets one entity reuse properties that another entity defines. Ardent distinguishes two ways to inherit.

- **Direct inheritance** follows the `base` property. It names exactly one immediate parent.
- **Indirect inheritance** follows the `tags` property. It lists additional parents.

Both forms are transitive. If A has base B and B has base C, A inherits directly from both B and C. Only B is A's
*immediate* direct parent. Here, *direct* means that every step follows `base`. *Immediate* means one step.

### Value inheritance

An entity inherits a property's declaration even when it uses only its own value. The property's formula determines how
ancestor values contribute to its effective value. Ardent provides two built-in functions for this purpose.

- `replace(this)` uses the inherited value until the entity overrides it. A local list replaces the entire inherited
  list. Clearing an optional property with `@unset-value` records local absence. The property stays unset even when an
  ancestor's value changes. `@restore-value` removes either kind of local override and resumes inheritance.
- `union(this)` combines lists only. It includes each distinct item once across the entity and all its ancestors, even
  when several paths reach the same ancestor. A reader can edit only the local contribution.

For example, a node inherits `[a, b]` and stores `[b, c]` locally. With `union(this)`, the Inspector shows `[a, b, c]`
on the property row and `[b, c]` on its `value` row. Removing `b` locally leaves it visible because an ancestor still
supplies it. `⁘system.root.commands` uses the same formula. A command inherited through both `base` and `tags` appears
once.

`#system.property` supplies `replace(this)` by default. A property can supply its own formula or clear the inherited
formula with `@unset-value` on the `formula` row. Without a formula, the property uses only its local value.
`@restore-value` on that row restores the inherited formula. Changing the formula preserves local contributions and
takes effect without confirmation.

## Qualified name

A property's *qualified name* combines the name of the entity that defines it with the property's local name, separated
by a dot. Inheritance preserves this name.

If A defines `foo` and B inherits it, the property is `⁘A.foo` even when B supplies its own value. If B also inherits
`foo` from C, the names `⁘A.foo` and `⁘C.foo` distinguish the two properties.

## Node

A *node* is an entity displayed in the Outline. Nodes sit at the bottom of the inheritance hierarchy. Each node has
`#node` as its immediate direct parent. A node can still have children in the Outline. For example, a function can
contain a parameter list without the list inheriting the function's properties.

## Tag

A *tag* is an entity intended to serve as a direct or indirect parent of another entity. It groups properties that
describe a concept in Ardent or in a plugin's domain. Prefix a tag name with `#` whenever you refer to it as a tag.
Examples include `#rust.fn`, `#markdown.header`, `#node`, `#action` and `#tag`.

### Required properties

A tag lists the qualified names of the properties it requires in `⁘system.tag.requires`. A *declared requirement* comes
from the tag's own list. Its *effective requirements* combine that list with all inherited requirements using
`union(this)`. The property list and inline rows mark each required property with `*`. The Inspector distinguishes
declared and inherited requirements and names every tag that requires the property.

For example, `#task.task` declares an optional due date. Its descendant `#task.recurring` requires `⁘task.task.due`. A
node that inherits `#task.recurring` is a recurring task. The reader can change the date but cannot clear it while any
tag requires it. Removing the last requirement leaves the date in place and lets the reader clear it.

A required formula can read only properties that the receiver also requires. For example, if the formula for
`⁘task.task.due` uses `node.properties.start`, then `#task.recurring` must also require `⁘task.task.start`. Ardent
checks every branch and follows dependencies through other formulas when you edit a declaration. It rejects a change
that removes the last guarantee for `start`, even if every existing task has a start date. A one-off task can keep both
properties optional. A formula can still use its own local input through `this.value`.

When a reader creates a node or assigns a tag, Ardent asks once for each missing required value. It prefills the draft
with a valid [default](#default-value). A valid local, inherited or derived value already satisfies the requirement.
Absence never satisfies a requirement. For example, a recurring task with no due date needs a date from the reader
unless the property supplies a valid default.

When a tag gains a requirement, Ardent fills missing values on existing nodes automatically. If the default is absent or
invalid, Ardent asks once for a replacement that works for all affected nodes. Each node stores its own value. Changing
the default later leaves those values intact. If the reader cancels or the replacement fails validation, the tag and
nodes stay unchanged.

## Rule

A *rule* has base `#system.rule`. It inherits a name and description and requires a Boolean formula and a message. An
invariant checks the result of an edit. A precondition checks the receiver before an action runs and may also read the
action arguments and host time. A passing precondition grants no permission.

The declaring owner and local name identify a rule. For a precondition the owner includes the action. Both
`⁘system.tag.invariants` and `⁘system.action.preconditions` use the fixed formula `union(this)`. Each rule applies once,
even when several prototypes contribute it. Every applicable rule must pass.

## Formula

A *formula* is an expression written in Common Expression Language (CEL) and stored as a value of type `Formula`.
Evaluation has no side effects. For example, `nextDate(node.properties["markdown.task.deadline"])` returns a
`datetime.DateTime` and leaves the deadline unchanged.

In a formula, `this` refers to the property whose effective value Ardent is calculating. The formula can read its local
value through `this.value`. If it reads its own effective value, directly or through another property, Ardent reports a
circular dependency.

A successful evaluation returns a value of the property's declared type or absence (`null`). Absence leaves the property
unset without applying a default or recording a local override. If evaluation fails, Ardent identifies the property and
reports the error.

## Action

An *action* is an entity with base `#action` that represents one atomic edit to an entity hierarchy. Setting a property
and creating a node are examples. Every activity a user or agent performs in Ardent involves an action.

An action has arguments and a `call` property of type `Operation`. An operation describes one call to an Ardent or
plugin function with its arguments. Only executing the action invokes the function. The call can have side effects and
may return no value. An action has no user interface of its own.

When referring to an action, prefix its qualified name with `@`, as in `@rust.rename`.

## Command

A *command* is an entity with base `#command` that coordinates an activity. It can invoke one or more actions and
interact with a hosted agent or a language server that speaks the Language Server Protocol (LSP). A command usually
provides a user interface to collect input and show results. Ardent implements commands in Rust. Plugins can implement
them in other languages. The `⁘root.commands` property lists available commands. Prefix a command's qualified name with
`>`, as in `>rust.rename`.

For example, a rename command can ask for a new name, ask a language server to prepare the edits and show the affected
references. If the user approves, the command invokes an action to apply the edit. Cancelling the preview leaves the
source unchanged.

## Reading the current implementation

The glossary uses short names for the model. In Ardent today, built-in tags use the reserved `system` namespace. For
example, the built-in node prototype is `#system.node` and the name property is `⁘system.root.name`. A project can
define its own `#node` independently. The Markdown plugin calls its heading tag `#markdown.heading`.

The [current inheritance rules](openspec/specs/node-tags/spec.md) give a Rust function the immediate base `#rust.fn`,
which in turn has base `#system.node`. The command `>rust.rename` inherits from `#system.command` through `>lsp.rename`.
It collects the new name and requests a preview of the [workspace action](openspec/specs/source-actions/spec.md)
`@rust.rename`. Only approval can run its `applyWorkspace(arguments)` operation.

`⁘system.root.commands` collects references through the base and tags. For example, `#datetime.date-property`
contributes `>datetime.nextDate` and `>datetime.previousDate`. Each uses the existing property writer. A reference alone
grants no permission to edit.
