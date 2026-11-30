---
id: decision-11
title: Users define computed node properties with CEL
date: '2026-11-30 09:17'
status: accepted
---
## Context

A reader wants a Markdown heading to show how many items beneath it are checked. Another reader wants the same heading
to show how many unfinished items have a deadline. The Markdown format plugin supplies the item's `checked` property as
the text `"true"` or `"false"`. The markdown-task view plugin stores the optional `deadline` field. These are inputs.
The reader supplies the name and formula for a new property.
[Markdown format plugin](../../guests/markdown/src/properties.rs) and
[markdown-task view plugin](../../guests/markdown-task/src/lib.rs).

## Decision

Use Common Expression Language (CEL) for user-defined computed node properties. A user chooses which nodes receive a
property and writes an expression that returns its value. Ardent supplies the outline and makes format properties and
stored view fields available. A reader can share a formula with a project without compiling a plugin. CEL supports
compiling an expression once and evaluating it with different inputs.
[CEL overview](https://cel.dev/overview/cel-overview) and
[language definition](https://github.com/cel-expr/cel-spec/blob/master/doc/langdef.md).

For example, a user defines `checked_count` on Markdown headings. In this example, `descendants` includes all nodes
below the heading, including items under nested headings. The sample `properties` map illustrates the inputs. Its
spelling and the storage syntax remain open.

```cel
descendants.filter(n,
  n.kind == "item" && has(n.properties.checked) && n.properties.checked == "true"
).size()
```

An empty heading yields zero. A plain list item has no `checked` key, so the presence test skips it. For a second
property, the user changes the test to `"false"` and adds `has(n.properties.deadline) && n.properties.deadline != ""`.
An unguarded read of a missing key raises an evaluation error. An invalid expression raises a compile error. Ardent
should identify the failing property and avoid publishing a failed calculation as a valid value.

A standalone Rust check with the `cel` crate 0.15.1 evaluated both formulas over the same descendants. The heading
started with a checked item with a deadline, an unchecked item without one, and a plain item. Adding a stored deadline
to the unchecked item changed only the second count. Checking that item in the source then changed both counts.

| Input | Checked count | Unfinished with a deadline |
| --- | ---: | ---: |
| Initial heading | 1 | 0 |
| Add the stored deadline | 1 | 1 |
| Check the item | 2 | 0 |
| Empty heading | 0 | 0 |

CEL terminates, but nested filters can visit the same nodes many times. The tested crate limits parser recursion. Its
public evaluation API in 0.15.1 exposes no budget for the total work of a formula. The implementation must demonstrate
an enforceable limit with the evaluator it ships. [Rust crate source](https://docs.rs/crate/cel/0.15.1/source/src/) and
[CEL language definition](https://github.com/cel-expr/cel-spec/blob/master/doc/langdef.md).

## Consequences

Both options can reuse a derived view entry's node path and named fields, and the rebuildable per-source cache under
`.ardent/cache/files/`. After a checkbox edit, sync rescans the source and recomputes the count from the updated
outline. A deadline-only edit must also refresh a formula that reads the deadline. Changing a formula or upgrading the
format plugin can change the result with identical source bytes. The specified source hash and view plugin version alone
cannot identify all these changes.
[Derived view schema](../../openspec/specs/ardent-schemas/spec.md#requirement-derived-view-file) and
[sync spec](../../openspec/specs/sync/spec.md).

The implementation task must settle where users define formulas, how they select nodes, and how expressions address
fields when several view entries or plugins offer the same name. It must also choose how Ardent tracks input changes and
bounds evaluation. The examples establish the required results without prescribing a configuration or cache format.

## Alternatives

Decision 3 describes a derived WebAssembly view plugin. A plugin author writes a component whose
`compute(outline, source)` returns view entries for one file. With the item's format properties available, the same
count takes one pass from leaves to root. In this pseudocode, each node's subtotal starts at zero.

```text
for node in reverse document order:
    if node.kind == "item" and node has checked equal to "true":
        subtotal[node] += 1
    if node.kind == "heading":
        emit entry(node.path, checked_count = subtotal[node])
    if node has a parent:
        subtotal[node.parent] += subtotal[node]
```

The draft interface supplies source bytes, parent indices and node paths. It also permits host queries for outlines and
backlinks. It omits format properties and general access to stored fields. With the draft alone, the author would need
to recognize checkbox markers from source bytes, and could not read an arbitrary stored deadline. A component can return
an error from `compute`. Ardent's existing Wasmtime host limits guest memory and meters instructions with fuel. The
committed view interface supports stored views. The derived call remains a design.
[Decision 3](./decision-3%20-%20Format-plugins-are-tree-sitter-grammars-with-outline-queries-and-view-plugins-are-WebAssembly-components.md),
[view interface](../../wit/view/view.wit) and [Wasmtime host](../../crates/ardent-format/src/runtime.rs).

WebAssembly suits authors who distribute reusable view plugins and need control over traversal. CEL lets a project
author write the count directly. Ardent can still use a derived view to run CEL expressions and emit the resulting
entries. The choice of language leaves that host design open.
