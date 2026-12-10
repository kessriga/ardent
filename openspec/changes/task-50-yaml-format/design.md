# Design

## Context

Decision-8 places format scanners in WebAssembly components. Decisions 1 and 10 assign readable paths and fingerprints
to the outline. Decisions 2 and 7 govern sync and retention of the last good structure after a syntax error. Decision-11
supplies the bounded CEL evaluator. The YAML guest can use these contracts without changing how the host persists
anchors or references.

The CEL evaluator receives `node` and a flat `descendants` list. The TUI already renders a computed name separately from
the source label, but groups tags by supplying package. Existing Markdown singleton items have a dotted node path and an
undotted ordinary display label.

## Goals / Non-Goals

Keep source ranges, intrinsic names and presentation independently available. Give projects a reusable way to summarize
explicitly tagged nodes. Use the existing package installation, outline, tag-resolution and refresh paths. Written YAML
scalars support source edits. Collections and aliases remain selectable.

## Decisions

### Edit the content property

Declare `system.node.content` as the primary property on Rust bodies and YAML entries and items. A format offers an edit
for a particular written value. Its editor metadata identifies the source range, initial text and editor mode. The
existing property writer prepares the replacement. Rust supplies its exact body interior, including layout. YAML
supplies decoded scalar text and preserves its source style where it can represent the new value. The host verifies the
revision, range, new value and surrounding outline before writing. Reading a saved restriction on an earlier content
verb disables the corresponding property action.

### Scan the written YAML tree

Implement the `yaml` guest under `guests/` with a tree-sitter YAML grammar that builds for the existing WASI target. Use
the shared query engine where captures preserve the needed ranges. The guest may walk the parsed stream to count
document nodes and handle flow-sequence elements, which have no dash to capture. A deserialized value tree would lose
the source spelling and alias sites needed for selection.

Emit one node per pair or sequence item. Give a keyed collection's children directly to its entry, and keep each mapping
in a sequence grouped under its item. Give a scalar entry or item its content, including an empty string when written as
such. Keep the source range on the written spelling, including quotes and block scalar indicators. Treat a collection or
alias as having no scalar summary. For a complex key with no scalar name, use the existing generic node kind and
positional path rules. A root scalar remains selectable at the file root. Count parsed documents, including explicitly
empty ones, rather than counting marker lines. An empty stream has only its file root.

`ardent-core` continues to derive node paths from the structural labels. Inserting a second document intentionally
introduces an extra path segment. Apply normal sync and anchor reconciliation. A pasted path may need updating. Direct
selection of an alias never traverses its target, so a recursive document has a finite outline.

### Resolve list positions and templates from declarations

Declare optional string `system.node.label` on `#system.node`. Ship the `utils` mixins as one shared, declarative
resource used by the release formats. Load that resource once into the resolved catalog so Markdown and YAML can use it
together or independently. Keep package provenance for diagnostics and retain duplicate-ID checks for unrelated
providers. The namespaced mixins carry their templates and formula definitions. The core built-in table owns only the
shared system declaration. A separate executable plugin or a new package kind would add a runtime requirement to read
static declarations.

For nodes whose format type includes the list-item mixin, derive a one-based position from the complete structural
outline before filtering or folding. Count only list items under the same parent. Pass that position to the Rust-backed
CEL function `listPosition(node)`. The mixin declares this call as the formula for its read-only integer `index`.
Computing it while visiting siblings avoids parsing an escaped or disambiguated node path. The mixin supplies
`item-label` and the list's default presentation. Assign it to both Markdown item types and the YAML sequence item type.

Resolve fields through the node's type and all assigned tags in `ardent-core`. Keep property identities qualified.
Expand a presentation template in the receiving node's context so `$name` reads its intrinsic name, `${key-value}` reads
the computed property, and `$label` remains the existing ordinary label. If the service summary fails, use the
separately resolved `item-label`. The inspector can show the failed declaration and reason without a second lookup or a
trailing colon in the outline.

### Count checkboxes on their list

The Markdown package makes its `list` type inherit `utils.check-counter`. The mixin declares two integer properties
whose CEL formulas count direct children that supply `utils.checkbox.is-checked` and the checked subset. Each
`markdown.checkbox` inherits `utils.checkbox` and supplies its Boolean state from its own `checked` source property. The
`markdown.list` type supplies the label template `$label [${checked-count}/${item-count}]`. Its separate `when`
predicate tests whether the total is nonzero. An empty label falls back to the ordinary list label. This keeps the
list's type and actions stable when a checkbox is added or removed. Selecting an interpolated string shows its authored
text on the property row. The `formula` field shows the authored CEL for calculated properties. Both counts and
presentation follow normal tag resolution in project and single-file browsing.

### Evaluate inherited formulas over direct children

Extend the computed component input analysis, its WIT contract and the CLI serializer together. `guests/computed`
identifies reads of `children`. The CLI provides the ordered immediate children only when a formula reads them. Expose
each child's intrinsic name along with its source properties. Expose the receiving node's resolved scalar inputs,
including `key-name`. Keep `descendants` and existing formula bindings compatible. Evaluate tag formulas under
per-document fuel and input byte limits, and detect cycles among formulas and templates before publishing values.

Use standard CEL list access for `children[1]`. For `key-value`, match direct children by intrinsic name, for example
`children.filter(c, c.name == node.properties['key-name'])`. Require exactly one match with scalar content before
reading that content. A list preserves duplicate names, which a map keyed only by name would discard. Refresh after
source edits, tag assignment or changes to inherited fields. A missing match, ambiguous match or collection produces an
inspector diagnostic and the base list presentation.

### Separate catalog grouping from settings ownership

Build catalog groups in `ardent-tui` from qualified tag IDs. Use the namespace's literal spelling and put unqualified
project tags under `project`. Preserve full IDs and supplying package metadata for inspection and edits. Keep settings
keyed by provider, with `system` for host settings and each plugin listed by its package name. A shared namespace cannot
identify which of two packages a user wants to configure.

Open the project and user configuration files in TASK-51's embedded single-file browser. Group the YAML nodes for
display and retain their original source paths, ranges and edit grants. Validate the complete candidate against the
selected scope before the single-file writer replaces the file. The calling browser retains its selection while the
reader switches scopes.

## Risks / Trade-offs

- A second document changes the paths for the first. Show the transition explicitly in the examples and test both
  directions.
- A list suffix can change when siblings move. Verify that a presentation-only change leaves fingerprints and references
  intact and that an actual source move follows existing sync rules.
- Package rebuilds and CEL interface changes can get out of step with the host. Refresh the released components and
  exercise the installed copies, including the legacy scanner fixture.
- Reading all descendants for every inherited summary would waste the evaluation budget. Bound input construction and
  reuse direct-child relationships across evaluations for one outline revision.

## Migration Plan

Ship the YAML component through the normal release installer and update flow. Keep project enablement explicit. Load
utility declarations with the relevant formats, without asking a project to copy their definitions. The configuration
reader rejects a top-level `computed` key. The visible singleton Markdown label changes on upgrade. Leave the node path
and saved anchor untouched. Users can remove the example's tag assignment to return to the default list presentation.
