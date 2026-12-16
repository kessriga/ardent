# Design

## Context

See [the proposal](proposal.md) for the motivating example. Today `PropertyDefinition.required` answers a question about
a declaration without knowing its receiver. Both `tags/creation.rs` and `TagDraft::required_fields` in `ardent-core`
consult it. The CLI also checks saved values and computed results, and the terminal uses it to filter choices. Changing
only creation would let the same node acquire different rules in the Inspector.

TASK-62 separated asking for a default from clearing a value. TASK-63 introduced local contributions, explicit absence
and formulas. Their existing behavior for optional properties stays intact.

## Goals / Non-Goals

One resolution for a given receiver must serve previews, rendering and writes. Validate the rules before changing data.
Preserve each node's ownership without duplicating a bulk value. Keep source writes, approval, validation of plugin
values and action grants with their existing owners.

This change does not add a general constraint language, a new value inheritance mode or a scheduler. The recurring task
example is a test fixture.

## Decisions

### Resolve requirements alongside the receiver

In `ardent-core`, declare `⁘system.tag.requires` on `#system.tag` as a list of Property references. Fix its formula to
`union(this)` and deny changes to that formula through declaration loading, editing, clearing and restoration. Only the
local list is editable. Allowing a replacement formula would let descendants hide a base requirement.

Use the existing prototype walk and typed union. Keep the contributing owners for each qualified key before
deduplication. Resolve availability against the contributor's declarations, including its ancestors. An unrelated tag on
a particular node cannot make a bad reference valid. Use the same result for a tag draft, a node and each prospective
child. Preserve existing ordering and formula scope. Never set a flag on a shared declaration on behalf of one receiver.

Move built-in requirements to the lists on their declaring prototypes. Under decision-8, `ardent-format` already
validates the qualified keys from the format plugin's `creation-drafts.required-properties` export. Group these by
declaring tag at import. Preserve other provider contributions and project extensions separately so an extension cannot
remove a provider rule. No plugin interface change is needed.

### Check the formula when the rule is defined

Use the Common Expression Language (CEL) input analysis from `guests/computed/src/inputs.rs` through `ardent-format`
(decision-11). In `ardent-cli`, bind names with the same scope as evaluation. Pass plain qualified dependencies and
their receiver contexts to `ardent-core`. Keep the plugin runtime and terminal outside core.

Validate the proposed declarations as a whole on load and before publishing changes to formulas, requirements, bases,
tags or property identities. Recheck affected descendants even if the declaring tag leaves the output optional. Walk
from each required result through every possible property read. Check membership in the effective requirement set at
each step. Track the active path to explain cycles and the first missing guarantee. Reuse completed checks within a
context. Checking only the current result would miss alternate branches and defer the error until an unrelated edit.

For example, if `due` reads `start`, a tag may leave both optional or require both. Requiring only `due` fails even if
all existing tasks happen to have a start date. Report the tag and `due` to `start` dependency. Do not silently add
`start` to the list.

The evaluator's scheduling graph omits ordinary stored inputs. Use the compiled read set before that filtering. Include
property references from templates and named computations. A dynamic property key or a read across child contexts needs
a provable required declaration for every possible target. Reject an unprovable read in a required formula. Local input
operations (`this.value`, `replace(this)`, `union(this)`) do not read another effective property. Reject a literal
`null` result or a statically evident cycle. Keep runtime errors distinct from successful absence. Never insert an
initialization value to hide a failed calculation.

### Separate supplied values from suggestions

In `ardent-cli`, resolve valid source, local, inherited, named child and derived values first. Evaluate prerequisites
before requesting a calculated result. Ask for the missing writable inputs and recompute after each answer. A formula
depending on its own local input can need that input. A read-only calculation has no writable answer. Report a failure
on the calculation if it cannot complete.

For an outstanding input, ask `ardent-core` for the validated property default. Use the type default only when no
explicit default exists. Keep the suggestion separate from an answer in the draft and approval scope. Treat zero and
false as present. Apply the existing nonempty checks for required Strings and Lists. Deduplicate by draft owner and
qualified key. Preserve the shared preview and approval contract for terminal, CLI and agent (decision-12).

In `ardent-tui`, render resolved origins and required marks on the normal property rows. Collect only local list edits
and draft answers. Keep all assignment paths on the same host checks. Recheck the candidate before saving, including
restores that could uncover absence.

### Give each initialized node independent ownership

A live lookup of the default would change existing values when the default changes. Copying that value into every entry
defeats the bulk requirement. The proposed schema 1 representation stores a typed value once in project configuration. A
qualified key in each affected anchored tag view entry points to that record. For example, these are excerpts from two
files.

`config.yaml`

```yaml
initial-values:
  p1: {property: issue.priority, value: 5}
```

A node's entry in `@tags.yaml`

```yaml
initialized:
  issue.priority: p1
```

Use a stable project-local identifier independent of the property name and node path. Reuse the record for equal typed
values of that property. Validate the key, type, link and exclusive ownership on read. Treat the linked value as the
node's local contribution for `this.value`, formulas, validation and inspection. The identifier never becomes a property
value. This uses the existing anchor, sync and storage decisions (decision-1, decision-2 and decision-4). The cache
cannot carry ownership.

A local edit replaces only that entry's link with a direct field. A permitted clear replaces it with explicit absence. A
valid restore removes it. Dropping the requirement preserves ownership. Follow existing rename, move, orphan and
reference reconciliation for these records. Include links in saved-use checks. Retire a record only after checking all
uses including orphaned entries. One node's edit must never mutate another's value. This proposal needs maintainer
approval before changing the on-disk format.

### Publish a requirement edit as one change

In `ardent-cli`, compare effective requirements before and after the declaration edit across tracked sources, including
nodes with no tag view entry. Evaluate existing values before asking for defaults. A prior explicit clear is missing.
Keep its ownership until a successful initialization replaces it. Preserve valid values and inheritance links. Reject
incompatible saved data with its location instead of overwriting it.

Group missing inputs by qualified property. Apply valid defaults to eligible receivers. If any remaining receivers need
a replacement, ask once for a value valid across those receivers. Validate each candidate in its own context, including
target eligibility and provider checks. Never grant a source edit to satisfy a requirement. An unavailable writer or a
group with no valid answer prevents the edit. A noninteractive load reports unsatisfied requirements without inventing
answers or changing user data.

Under the project lock, check revisions, affected membership and permissions again. Reuse the declaration edit journal
for configuration and all affected tag views. Recover interrupted writes through sync. A concurrent change invalidates
the preview. An independent write per source would risk publishing a requirement before its values.

## Risks / Trade-offs

- **Large projects.** Discovering all receivers costs a project scan. Limit that work to changes that can alter
  effective requirements. Ordinary optional value edits need no dependency repair.
- **Unprovable reads.** Some dynamic expressions remain usable only for optional results. Identify the read and context
  so the author can choose a qualified, guaranteed input.
- **Shared storage.** A link adds an ownership state. Test it across cache loss, moves, reference repair and deletion.
  Reject broken or conflicting records before writing.
- **External changes.** A plugin or source change can leave incomplete data. Preserve affected records, identify the
  property and leave independent nodes usable. Do not turn a calculation error into a default.

## Migration Plan

1. Read legacy property flags into their declaring owner's local requirements. Keep node-local rules on their original
   entry. Merge equivalent contributions and diagnose ambiguous mappings. Leave argument, application and composite
   field flags alone.
2. On the next save of that declaration, write qualified `requires` entries and omit its old flag. Leave untouched files
   alone. Document the equivalent manual change and the new ownership keys in the README. Update the object model to
   explain formula guarantees.
3. Older readers reject unknown keys. Before rollout, preserve a matching revision of configuration and authored views.
   To roll back after a write, finish pending recovery, preserve subsequent user edits and restore a compatible set
   together. Do not discard links or restore configuration alone.
