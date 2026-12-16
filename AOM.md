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

The Inspector can show a property directly by its local name, such as `name`. Everywhere else, write its
[qualified name](#qualified-name) with the prefix `⁘`, as in `⁘root.name`.

## Value type

A *value type* defines what a property can hold. Ardent supplies built-in types, and plugins can supply additional
types. Each implementation, whether in Rust or another plugin language, must follow the same interface for managing the
value's lifetime, accessing its data and representing it.

Each value type is an entity with base `#type`. Its `property-base` names the prototype for properties that hold its
values. The default is `#property`. For example, `⁘issue.due` and `⁘markdown.task.deadline` both have
`type: #datetime.DateTime`. Their common base is `#datetime.date-property`, which inherits from `#property`. Changing
the type changes the base without changing the qualified name.

A *composite type* has fields defined in the implementation language. For example, the `datetime` plugin defines
`datetime.DateTime` with a required `date` field and an optional `time` field.

## Value

A *value* is an instance of a value type. An instance of a composite type is a *composite value*. For example, a
`datetime.DateTime` with `date` set to `2028-02-29` and `time` unset is a composite value.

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
| Action, Argument, Command, Formula, Operation | Absence |
| Color, Value, Dyn, `datetime.DateTime` | Absence |

When Ardent needs a default, it uses the property's explicit default first. Otherwise it uses the type's intrinsic
default. Ardent rejects an invalid explicit default when the reader saves the declaration. For example, if
`⁘issue.priority` permits 1 through 10, the reader can specify 5 but cannot specify 20. Without an explicit default, the
declaration is still valid. Ardent checks the intrinsic zero when it needs a value and rejects it for this property.

Assigning a tag leaves missing optional properties unset, even if they have defaults. An explicit `false`, `0`, `""` or
`[]` is a value. Pressing `x` (`@unset-value`) on a writable optional property clears its value without applying a
default. Changing a default affects future uses only. If the reader changes the priority default from 5 to 7, nodes that
received 5 keep it.

## Inheritance

*Inheritance* lets one entity reuse properties that another entity defines. Ardent distinguishes two ways to inherit.

- **Direct inheritance** follows the `base` property. It names exactly one immediate parent.
- **Indirect inheritance** follows the `tags` property. It lists additional parents.

Both forms are transitive. If A has base B and B has base C, A inherits directly from both B and C. Only B is A's
*immediate* direct parent. Here, *direct* means that every step follows `base`. *Immediate* means one step.

### Value inheritance

The `⁘system.property.inheritance` strategy determines how an entity combines its own value with values from its
ancestors. The entity inherits the property declaration under all three strategies.

- `none` ignores ancestor values. Local values and applicable defaults remain available.
- `replace` uses the inherited value until the entity overrides it. A local list replaces the whole inherited list.
  Clearing an optional property records local absence. The property stays unset even if the ancestor's value changes. A
  separate action removes the local value or local absence and restores inheritance.
- `union` combines local and inherited lists. Each distinct item appears once, even if several ancestors supply it. An
  entity can edit only its own contribution. An item remains visible as long as any ancestor supplies it.

For example, `⁘system.root.commands` uses `union`. A command inherited through both `base` and `tags` appears once.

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
from the tag's own list. Its *effective requirements* combine that list with all inherited requirements using `union`.
The property list and inline rows mark each required property with `*`. The Inspector distinguishes declared and
inherited requirements and names every tag that requires the property.

For example, `#task.task` declares an optional due date. Its descendant `#task.recurring` requires `⁘task.task.due`. A
node that inherits `#task.recurring` is a recurring task. The reader can change the date but cannot clear it while any
tag requires it. Removing the last requirement leaves the date in place and lets the reader clear it.

When a reader creates a node or assigns a tag, Ardent asks once for each missing required value. It prefills the draft
with a valid [default](#default-value). A valid local, inherited or derived value already satisfies the requirement.
Absence never satisfies a requirement. For example, a recurring task with no due date needs a date from the reader
unless the property supplies a valid default.

When a tag gains a requirement, Ardent uses the same default for existing nodes that lack a value. It can supply a valid
default without saving a copy on each node. If the default fails validation, Ardent asks once for a replacement that
works for all affected nodes. If the reader cancels or the replacement fails validation, the tag and nodes stay
unchanged.

## Formula

A *formula* is a property written in Common Expression Language (CEL). The property's value type is `Formula`.
Evaluating the expression always yields a value and has no side effects. The result has its own type. For example,
`nextDate(node.properties["markdown.task.deadline"])` evaluates to a `datetime.DateTime` and leaves the deadline
unchanged.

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
