# Design

## Context

Decision 11 selects CEL for project-defined properties. The Markdown format plugin supplies `checked` as text. The
markdown-task view plugin owns stored deadlines. The CLI currently joins display rows and edit targets when it opens a
document. By that point, two rows with the same name can have different owners. The terminal browser reads the node's
ordinary label directly from its outline. Decisions 1 and 10 define node addressing and sibling positions.

## Goals / Non-Goals

Give formulas access to the current document and its resolved entries. Keep the computed values available to both the
inline property rows and the name template. Cross-file queries, dependencies between formulas, and persistent result
caches are outside this design.

## Decisions

### Address each definition by node path

Use the format plugin name and the exact node path as the two keys under `computed` in the schema-1 project
configuration. One node owns its CEL formulas, string templates and optional display name. Renaming or moving the node
in source can change its path. Update the key to apply its definitions at the new path. Reject duplicate keys. Keep the
parser and rule data in `ardent-core` beside the project configuration. Preserve the setting when the plugin picker
saves an existing project, as required by the layout spec.

### Keep formula inputs separate by origin

In `ardent-cli`, assemble inputs before `sync::views::properties` flattens contributions into display rows. Reuse the
same resolved anchors and validated fields. For each node, expose `kind`, ordinary `label`, `properties` (source text
values), and `views` (plugin name to list of stored field maps in view-file order). A missing plugin key means there are
no eligible entries for that node. Preserve stored field types. Two entries can have the same field without one hiding
the other. Match only enabled, available plugins and exclude orphans. The input node and each descendant use the same
shape. Descendants exclude the input node itself and end at its subtree boundary. The `in_section` flag is false for a
descendant beneath or at a nested node of the selected kind. A Markdown heading can use it to count its own checklist
items.

The layout delta gives both progress formulas. This third property counts each unfinished item once, even if two entries
give it a deadline. Add it alongside `checked_count` and `task_count` in the same `properties` mapping.

```yaml
unfinished_with_deadline: >-
  descendants.filter(n,
    n.in_section && n.kind == "item" && has(n.properties.checked) && n.properties.checked == "false" &&
    "markdown-task" in n.views &&
    n.views["markdown-task"].exists(e, has(e.deadline) && e.deadline != "")
  ).size()
```

### Evaluate one document revision and bound the work

Compile formulas on rule load. In the CLI document loader, evaluate each formula for the node that owns it. Use
document-order subtree ranges to share one set of node facts. Evaluate from fresh inputs on open, refresh and successful
stored edits, including when only the configuration or an enabled view changes. Reuse the format-detail cache for its
existing source inputs. Reusing computed results by source hash alone would miss a deadline edit. Append configured
definitions after the existing rows so stored fields retain their edit targets. Keep failed definitions available for
editing with their diagnostics.

The implementation embeds CEL 0.16.1 in a WASI component. Wasmtime 49 limits each compile or evaluation call to 40
million fuel units and limits guest linear memory to 64 MiB. CEL also limits comprehensions to 100,000 iterations. The
host accepts expressions up to 16 KiB and serializes at most 1 MiB of input per formula. Counts that share the same
inputs reuse that serialization on a node. The component tracks the current node and its descendants separately. It
records literal view names and requests all providers for dynamic lookups or reads of a whole view map. A failed
provider affects only formulas that need it. Each document refresh divides 240 million fuel units among the compiled
formulas on configured nodes in the document. Each formula's share pays for input preparation (eight units per byte plus
eight per request), guest evaluation and recompilation after a trap. When a formula exhausts its share, the browser
continues with the other formulas.

In qualification with the release guest and Wasmtime 51, the three sample formulas used 9.34–12.91 million fuel units to
compile and 234,000–270,000 to evaluate on three items. Nested filters and large intermediate lists stopped on fuel
exhaustion. The fast gate exercises budget exhaustion and recovery on the application's pinned Wasmtime 49 host.

### Render and edit string templates and formulas

Expand string templates after evaluating formulas. Bare placeholders use ASCII letters, digits and underscores, starting
with a letter or underscore. Braces accept the full property-name grammar, including hyphens. Reserve `label` in both
forms. Substitute scalar values as plain text, use `$$` for a dollar sign and report malformed or unresolved
placeholders. Treat substituted text literally. This lets authors reuse integer counts without adding CEL conversions or
quoting expressions inside a second language.

List `name` beside other configured properties. The inline editor opens the original string template. The floating
editor opens the CEL definition of a formula. Save the edited definition using its exact format, node path and property
name. Recheck its original value before saving so a stale draft cannot overwrite a newer edit.

Pass display names by node index alongside existing properties in the TUI document. The renderer uses its existing
printable-text handling, indentation, marker and color. Keep the ordinary label on any template failure and attach a
diagnostic identifying the rule, node and reason. Keep using the outline for navigation, source ranges, structure
serialization, anchor resolution and fingerprints.

## Risks / Trade-offs

- Deep outlines multiply the cost of descendant scans. Exercise nested headings as well as nested CEL filters in the
  budget tests. Avoid evaluating formulas on each repaint.
- An unavailable format property provider can resemble a successful scan with no checkboxes. Carry known input failures
  into diagnostics so a failed load cannot silently publish a zero from an incomplete input.
- An older binary rejects unknown project configuration keys. To use that binary on a configured project, remove the
  optional `computed` section. Existing projects need no migration.
