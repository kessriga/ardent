# Supply inputs for one file

[Crate README](../README.md) · [How evaluation works](evaluation.md) · [API reference](reference.md)

Start with [the ticket example](../examples/evaluate_ticket.rs). It needs only an outline, tag definitions and
assignments. Add the inputs below as your host acquires source properties, stored view entries or provider functions.
Keep the outline, source bytes, entries and declarations from the same revision.

## 1. Choose the receiver and its tags

Build the final outline before assigning row indices. If the project creates named children, add them first and remap
any source rows whose node indices changed. Resolve anchors against that outline.

Pass `ResolvedFile::new` the outline, its `TagDefinitions` and a map from node index to ordered tag IDs. Use the node's
`type_tag` for its base. Keep `urgent` and `review` as separate IDs in assignment order. The Inspector can render them
as `#urgent #review`.

For a real scan, follow [document assembly](../../ardent-cli/src/browse.rs) and
[named child resolution](../../ardent-cli/src/sync/views/children.rs). The ticket example sets the root type to
`system.node` directly because it builds a synthetic outline.

## 2. Bind each property once

Choose a unique row for each property on the node. `bind` takes the slot, the declaration ID, a typed local contribution
and optional supplied text. These three calls illustrate alternative bindings for the first ticket. Use one binding per
slot in each revision.

```rust
file.bind(SLOT, KEY.into(), None, None);
file.bind(SLOT, KEY.into(), Some(Some(FieldValue::Integer(4))), None);
file.bind(SLOT, KEY.into(), Some(None), None);
```

| Local contribution | Effect on replacement |
| --- | --- |
| `None` | Leave the local value unspecified. In the first ticket, `review` supplies 5. |
| `Some(Some(FieldValue::Integer(4)))` | Set the local value to 4. The formula returns 8. |
| `Some(None)` | Clear the property. The inherited 5 is masked. |

A clear can leave the formula without a usable input. Inspect `property.effective` to distinguish a successful absence
from a calculation error.

For a string property, `Some("")` in the fourth argument supplies empty text. `None` supplies no text. Preserve that
distinction when converting a provider row. Empty text can participate in a formula even though it cannot satisfy a
requirement on its own.

## 3. Include defaults and repeated entries

For named children, collect the matching defaults while the catalog is available to borrow. For example, given a child's
slot and a qualified key, copy the matching default before moving the catalog into the file.

```rust
let defaults = Defaults::resolve(&definitions, &outline, &tags)?;
let child_default = defaults.child_default(slot.0, key).cloned();
let mut file = ResolvedFile::new(outline, definitions, tags);
if let Some(value) = child_default {
    file.child_defaults.insert(slot, value);
}
file.bind(slot, key.into(), None, None);
```

Keep the owner so `file.origin` can identify who supplied the default. A local contribution takes precedence for
replacement.

When two view entries supply the same declaration, give each row its own ID. Map both IDs to the qualified key in
`file.view_declarations` before calling `bind`. The following fragment uses two rows of an outline with the
`markdown.task.deadline` declaration.

```rust
let key = "markdown.task.deadline";
for (row, entry, text) in [(0, "a", "2028-02-29"), (1, "b", "2028-03-01")] {
    let id = format!("@view.{entry}.tasks.deadline");
    file.view_declarations.insert(id.clone(), key.into());
    file.bind((node, row), id, None, Some(text));
}
```

Read a particular row with `file.at((node, row))`. A lookup by `file.property(node, key)` reports ambiguity. Choosing
the first row would make the value depend on display order.

For a property declared on a single view entry, supply its definition in `file.property_definitions` under the entry's
qualified key before binding. Include the entry ID, node index and members in `file.local_members` before evaluation.
See [the CLI's property projection](../../ardent-cli/src/browse/properties.rs).

## 4. Supply facts that formulas and rules can read

Start from `ardent_eval::predicates::ReceiverInputs::default()`. Use the same typed facts for formulas and action
checks.

| Available input | Where it goes |
| --- | --- |
| Rows from a format plugin | Convert `SourceRows` to `SourceInputs` and assign it to `receiver.source`. |
| Source bytes | Call `receiver.source.include_source(index, node, bytes, &file.tag_definitions)` for each node. It adds the written range when available and can supply missing content. |
| Fields from a stored view | Group validated `Fields` in `receiver.stored.entries` by node index, then view name. Keep a vector of entries for each view. |
| Functions for this document | Set `receiver.functions` from `NodeFunctions::for_document` for the matching format, bytes and outline. |
| Unavailable source properties | Set `receiver.source_error` to the provider's error. |
| A failed view or entry | Put a `ProviderErrors` under its view name in `receiver.stored.errors`. Use `file` for a whole view or `entries` for affected node indices. |

Keep provider failures distinct from empty results. A failed view can explain why a deadline cannot be read while an
unrelated priority still evaluates. The [input tests](../src/file.rs) cover both failures and repeated entries.

## 5. Evaluate against the current environment

Use `Rules::default()` for the ticket. For project data, implement `Environment` on the host's provider snapshot and
call `Rules::from_environment(&snapshot)`. Include the current declarations, format plugins, value plugins, reference
targets and optional compilation directory. See the [CLI implementation](../../ardent-cli/src/sync.rs).

Call `rules.resolve(&mut file, &mut receiver, None)?` once after binding the rows. For a restore, pass the affected slot
as the last argument after removing the local override from the proposed inputs. Inspect the result with
`file.property(node, key)?` and [check the proposed revision](validation.md) before saving.
