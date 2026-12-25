# Design

## Context

**Ardent supplies the environment. CEL evaluates the expression. Ardent observes the execution.** No Ardent-specific
analysis of expression structure may determine which runtime values are available. The declaration, receiver and action
supply the environment. CEL selects variables, map keys and branches. Verify that deferred reads give the same result or
error as complete maps within the execution limits.

Preserve a failed calculation as an error on the property. Keep its formula editable and keep independent results
available. Preparing, transferring or caching a value never counts as reading it. Only the operation that CEL executes
determines which data to load and observe. Every executed read, including a collection operation, must preserve the
identity of each dependency and report provider failures that affect the read. Every failed effective value retains its
identity and cause across evaluation, rule checks and presentation, regardless of how the value was supplied. Passing a
reference through a collection preserves its identity. Only the operation that uses the reference determines which
fields to request. Compare named declarations by type and qualified name alone for equality and list membership, even in
lists that mix declaration kinds. These comparisons must neither request nor read the declarations' property values.

Save authorized changes that the writer can represent safely. Report failed invariants and missing or invalid effective
values on the resulting entities. Ask only for inputs an action or format needs to construct the result. Never infer
questions from a formula or fill existing nodes when a requirement changes. Check permissions and preconditions against
current inputs. A broken precondition prevents its action.

Define each Ardent operation's contract once. Enforce it on the value CEL passes to the operation, including after a
dynamic lookup. Node functions require an `ardent.Node`. Only the current property's contribution can supply `replace`
or `union`. A map with matching keys cannot stand in for either receiver.

Each logical input has one owner and one accounting state per evaluation. For the same executed reads, transport order
must preserve the result or error, dependencies and input cost. Meter the actual work separately.

## Goals / Non-Goals

Keep the shipped runtime, the upstream checker and the existing permission and resource limits. Avoid a fork, a second
interpreter and a compatibility mode for the pre-release syntax.

## Decisions

### Give each decision one owner

The owning module resolves the inputs and exposes a typed result. Consumers may select and present that result without
reconstructing the decision. Keep live data separate from declarations. Load it only for the operation that needs it.

The format plugin names its construction inputs. The host prepares source in memory and scans it. Only the resulting
outline determines the owners, writable declarations and inherited values of stored properties. Listing actions never
needs the targets of an optional stored reference.

The evaluator collects declaration errors for both sync and the browser. Check project declarations with the function
signatures of all enabled formats. Keep document execution bound to the open file's provider. Merge errors by identity
with failures on the receiver. The error outline and message bar count use the same collection.

### Check declarations once in the author's scope

Use the current `cel-core` checker for known names, types and overloads. Use `cel` to compile the original source and
run it inside the existing WebAssembly limits. Ardent checks permissions, purity, permitted inputs, provider identity
and the destination type. Never retry a rejected program with a weaker check.

Use one contract for each operation's inputs, result type and behavior, including unary and binary operators. Use the
same numeric conversions in the checker and evaluator. Negate an unsigned integer by subtracting it from signed zero and
check the range when CEL executes the operation. An Integer can reach CEL as a signed or unsigned value. Keep integer
comparisons exact, including comparisons with a double. Require both operands of `%` to be integers.

Reuse a compiled program only for the same source, bindings, declarations, purpose, action parameters and provider
revision. Invalidate previous sync diagnostics when the language changes. Check each action with current typed arguments
and one clock snapshot. Supply the current node's local declarations when the program runs so the same invariant can
serve every node that inherits it. Only discovery may defer unanswered arguments.

### Give entity references one identity

The host supplies declarations and typed fields. The guest binds the same native CEL struct to an argument and a lookup.
`arguments.property != property(task.count) || arguments.value >= 0` rejects a negative count for that declaration. It
permits a negative `review.count`. Compare `.qualified_name` when the expression needs text.

A rule on `#review` sees effective values in `entity.properties` and declaration metadata in `tag("review").properties`.
Both objects identify the same tag. Comparing them requests no property values. An explicit read in the same rule still
requests the selected property.

A node's identity consists of its evaluation and outline index. The same child can expose different content through
`children` and `descendants`. Equality and list membership use only the identity. Explicit field reads still use the
property view for the selected collection.

A declaration carries its qualified name, short name and a bounded map of metadata.
`property('utils.checkbox.is-checked')` handles names outside CEL identifier syntax. The reserved owner `self` binds to
the current node's view entry at execution. The same declaration uses `self.priority` in stored fields, requirements and
CEL. Decision 4 keeps the entry with its source file. A tag named `self` would make a stored key ambiguous, so Ardent
rejects that ID. The receiver and the proposed value remain separate from the declaration. Bind tags, actions and nodes
as native structs too. Keep iteration and membership on the real maps.

Resolve the short name against the internal declaration ID before publishing map keys. A local property has one
qualified key, such as `self.priority`, and a short key where the scope allows it. Both keys track the same property.
Keep the view entry ID private even when CEL requests the entire map. Only a host binding or action argument can supply
an internal ID. Check it against the current receiver. Treat every string passed to `property()` as a public name.

The writer parses text at the input boundary. Pass the accepted value and its declared type to the rule. For workspace
actions, keep the matching offer with the values it accepted. The set-property signature declares `value` as `Dyn`
because the selected property determines its type. Carry entity kinds across the guest boundary for these values.
Resolve each identifier through the same catalog as `tag()`, `property()` and `action()`, including list items.

### Validate a rename like any other edit

Keep the authored CEL text. Check the current action and preserve references to the renamed declaration. Evaluate
formulas and invariants on the resulting entities. A new short name can shadow an inherited name. A lookup inside an
unexecuted branch can fail on a later edit. Report the error when the rule or formula reaches it. A dynamic key or
comparison with an entire map creates no extra restriction on renames.

### Fetch values when CEL requests them

The CEL variable resolver looks up qualified names in the catalog. It loads the receiver, children and descendants
independently. The receiver has one value under both `node` and `entity` on a node. Each property formula can read
`this` as a whole map or request a single contribution. Check each proposed move with its actual arguments.

Use the same operation declarations to configure both CEL engines. Register node functions with the runtime's native
`ardent.Node` type. Keep the contribution's map interface and check its identity when `replace` or `union` runs. Passing
either receiver through a list or map preserves its identity.

The host sends the indices of children or descendants when CEL requests the collection. Counting nodes loads no fields.
Selecting a field such as `name` requests its value on that node.

A node carries handles to its fields, properties and views. A tag receiver carries a handle to its effective properties.
A handle stays with the CEL value through collections and function calls. A membership test with `in` requests only the
key's presence and read metadata. Each selected key holds either a membership result or a loaded entry. A lookup
replaces the membership result. Size, iteration and map equality need all entries. A rule checks stored provider values
once on the complete map, including entries cached by an earlier lookup.

Count the initial variables and the encoded entries of each map against one 1 MiB input limit. A membership marker
occupies one byte, so even the smallest value fits in its place. When the host supplies that value, replace the
membership charge with the entry's size. Charge execution fuel for every request and reply.

One evaluation owns the handles. The node index and map kind identify each handle. A node reached through both
`children` and `descendants` shares its field and view caches. Keep direct-child properties separate because the content
fallback can differ. To complete a map, request only the remaining entries. The guest keeps the binding and any error
with each cached entry. This makes the input cost independent of lookup order. The first property read on a tag builds a
name index for that receiver and the rule author's scope. Both the index and the handles expire when the evaluation
ends.

The guest calls `read-map` synchronously. Wasmtime keeps its store between calls. Use `scoped-tls-hkt` to borrow the
current document only during evaluation and clear the binding before invoking a provider that can suspend the worker. A
short name still follows the rule author's scope. A map key such as `self.priority` belongs to the node that supplied
the map. In a rule on the parent, `property(self.priority)` continues to select the parent's declaration.

Start formulas in declaration order. When CEL asks for a pending property, wait for that row and resume the formula once
the row has a result. Only a cycle of actual waits establishes a cycle between formulas. Formulas and templates share
one table of calculated values keyed by node and property row. Keep each result until the document consumes it.

### Check the value that ran

A required property needs a valid effective value. A formula may guard an optional input. An unread branch creates no
obligation. A successful `null` means absence. Absence, empty text and an empty list cannot satisfy a requirement. Zero
and false can. Wait for pending calculations when CEL requests them and diagnose cycles. A prototype can defer a missing
contribution or node input to its instances. Exclude the current calculation from enumeration. An explicit lookup of its
own result still forms a cycle.

### Separate publication from diagnostics

Keep the writer's checks for representation, ownership, structure, freshness and reference updates. A published edit
remains successful when evaluation reports a problem. Keep refresh and recovery errors distinct. Evaluate the saved
state for the error outline and sync. No operation needs a comparison of old and proposed failures. Keep action
preconditions on each current target, including each step of a hosted plan. Preserve typed values the caller supplies
explicitly. Do not copy defaults into existing nodes or ask questions to satisfy property requirements.

Keep the child type as the only creation argument. Parse CLI and command bar flags into the same named bindings that the
hosted agent supplies. Only a format's advertised input name selects its role and declaration from a flag. Keep
structured role bindings available to the hosted agent. Resolve each named input once into its signature slot and retain
other assignments until the format has all construction inputs. Keep a partial preview tied to the source, format,
catalog and parent tags. Recheck its scope before continuing.

Check the current format bindings before passing slots to the component. Preserve omitted inputs as `none` through
`creation-slots`. The earlier ordered interface can represent omissions only at the end of the signature. Report an
unsupported omission before calling that interface. In the command bar, keep the source ranges of the flag name and
value while decoding quotes so Tab can replace either side of `=` independently.

Scan and compose the proposed source. Resolve each stored assignment on the root or an actual relative node path. Accept
a short name only when it selects a single property. Reject duplicate writes, including aliases. Check explicit values
and reference targets before publishing. Pass only checked assignments to the writer. Include actual declarations,
applicable defaults and the proposed changes in the approval digest. Omitted properties stay inherited. Project tag
drafts also check their explicit fields against their proposed tags.

Record each input's identity and revision at the read that supplies it. A prepared creation always carries the project
configuration revision, the destination tag view revision (including absence), the authored positions and the paths and
fingerprints of the new subtree. Resolve links against their original owners before renumbering. Keep the revisions of
the selected sources and the tag views that supply those owners or their ancestors. A stored write is optional.

Use a cached outline to check a conflicting assignment only if the project still tracks the file and the source and
format plugin match the cache. Scan a tracked file with its current format plugin when the cache is missing or stale.
Preserve projected outlines for earlier steps in a plan.

Keep the original parent and child type with every prepared creation, including those without preconditions. When CEL
reads a calculated property, carry the reference targets that contributed to its value through any further calculations.
Record the sources and assignments behind the targets the creation precondition reads. A skipped branch adds no
dependencies.

Under the source lock, verify the recorded inputs. Use one fresh set of tag assignments to check both the original
parent and the new subtree. Recheck the parent's grants and disabled actions. Run applicable preconditions with current
stored views and a fresh clock. Earlier plan steps have already written their changes by this point. If a rule now reads
a target outside the verified set, require a fresh review.

Exchange the source only when the staged bytes match the authorized edit. Discard staged creation and reorder records if
any check fails. Recovery finishes an exchange that already took place.

A failed calculation carries its original cause and the path of properties that led to it. Each failed read adds the
property's name to the path. Only propagate that failure if CEL returns it or a rule requires the failed value. Preserve
the entity, formula and local contributions. Never substitute an earlier value or a default. Let readers save and reopen
invalid property formulas, repair one while others remain and perform independent edits. A rule must return Boolean
true. Reading a failed value, including through a presence test, fails the rule. Checking a stored key with `in` or
reading the raw view entries does not decode the stored value.

### Show errors where readers can repair them

Keep one entry per failed property or invariant on each receiver. Include invalid optional stored values and preserve
the original text for repair. Show the cause first in the Inspector and the dependency path below it. Reserve space for
the red count on the right of the message bar before wrapping messages or paging help. Show the shortcut only when the
reader can use it. Pressing `E` in the explorer, outline or source pane shows the affected nodes in document order in
the outline pane. Unfold a node to see the invalid properties and failed invariants. Keep the source pane on the
selected node. Enter opens the selected property in the Inspector by default. Honor personal key bindings in the error
outline and its hints. List project declaration errors in their own section, including errors on tags with no instances.
Open the section or an individual message in the text viewer. Refresh removes repaired entries. Sync reports rule and
property declaration errors together, even for unused formulas. Runtime warnings follow the affected input revision. A
false precondition alone refuses an action. Do not execute actions to populate the list.

### Retain the TASK-66 evidence

Keep the original 88 rows and measurements intact. The executable expectations in
`crates/ardent-eval/src/inherited/corpus.rs` check load and edit in the same environment. Run the 57 accepted cases on
empty and populated inputs with both complete and deferred maps. Compare results and errors on the same compiled
program. The other 31 fail at declaration. The following cases changed phase.

| Case | Empty input | Populated input | Reason |
| --- | --- | --- | --- |
| `qualified-result`, `prop-full-name` | Error | Error | An indexed result must be Boolean when the rule runs. |
| `required-optional` | 0 | 2 | CEL skips the optional branch. |
| `required-dynamic` | 0 | 2 | The receiver selects a valid count. |
| `required-child` | Error | 2 | Only the second input has a child. |
| `required-cycle` | Error | Error | The receiver cannot supply its own pending result. |
| `required-absent` | Absent | Absent | A successful null leaves the requirement unsatisfied. |

The three selector cases use explicit property lookups. The string concatenation case reads `.qualified_name`. The
original data stays available for comparison.

The regression checks all 114 evaluations against the complete inputs.

### Bound the cost of a lookup

Compare the same lookup with one and 1,200 declarations under the same prefix. Resolving a qualified name should require
one catalog lookup even when many declarations share its prefix.

The checker resolves qualified names on demand against the sorted declaration catalog. Runtime lookups use the same
catalog. Compile a sum of 24 child maps during Markdown sync with the real declarations and format functions. Sync tests
compile 30-term sums at both ends of a tag with 1,200 properties, including the declaring tag's aliases, type
information and metadata. The full input and fuel limits apply.

## Risks / Trade-offs

A successful run cannot certify future inputs. Report newly reached failures and retest after repair. Many distinct keys
can require more host calls than one complete map. Keep the existing memory, source, input, iteration and fuel limits.
Compare requested inputs with full input on the same program, including error cases.

## Migration Plan

Ship the guest with the host at version 0.0.0. Update examples and fixtures directly. No migration tool or dual syntax
is needed.
