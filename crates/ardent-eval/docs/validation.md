# Check action preconditions and report errors

Use the current revision to decide whether an action may run. After an authorized write, evaluate the saved revision and
show its diagnostics. An unsatisfied property requirement or invariant leaves the edit in place.

## Check declarations

Standalone sync calls `RequirementValidator::catalog` for rule and formula declarations and `local_errors` for
node-local declarations. A declaration error makes verification fail. Opening the document for repair still works. Keep
installed plugin contracts, storage syntax, identities and writable types valid at their boundaries.

## Inspect the saved revision

Bind the receiver's inputs and call `Rules::resolve`. Read `file.requirement_errors` by node and property row and
`file.invariant_failures` by node path and rule ID. For an optional formula inspect the property's `effective` result.
Use `predicates::check_tags` with the Inspector's tag results to include project declarations that have no instances.
Sync reports warnings for missing values and failed invariants.

A missing value, an empty String or an empty List fails a requirement. Zero and false are valid. A formula can produce a
result even when a local input is absent. An explicit clear suppresses inheritance. Restoring inheritance removes the
override, even when the provider has no usable value.

## Create and assign

Only a required format input can hold up construction. Validate explicit bindings against the declaration, preserve
inherited values and leave omitted fields alone. Applying a tag or adding a requirement needs no answers from the
reader. A prototype may leave contributions and node inputs to its instances.

## Recheck an action before execution

Use the current file and its matching `ActionContext`. When listing actions, use `Invocation::discover` with the known
selector, if any. A rule that reads an unanswered argument can wait. Reading the whole argument map also waits. A known
key is available immediately. A skipped branch has no effect on the offer.

Before writing, construct a new invocation with the accepted values. For a source property, pass its declaration key,
`ValueType` and accepted `FieldValue` to `Invocation::set_property`. For a workspace action, pass the result of
`WorkspaceActionOffer::authorize` to `Invocation::workspace` and use its `values()` for the provider. Call `check` on
the current receiver or pass an explicit clock to `check_at`.

Use `edit_calls` for an Inspector edit. When a reader edits a local formula, `arguments.property` identifies the
declaration and `arguments.value` holds the formula text. For a tag assignment, the proposed list contains native
`ardent.Tag` values. When a reader adds a property, `arguments.property` identifies the proposal. The receiver still
exposes its values before the edit.

A passing precondition grants no action. The host checks membership and permissions, checks that it can persist the
change and confirms the inputs still match before it writes. For a working example, see
[the action checks](../../ardent-cli/src/sync/actions/rules.rs).
