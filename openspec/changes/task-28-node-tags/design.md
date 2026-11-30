# Design

## Context

The format scanner reports structural kinds. The host builds the file root and uses the outline to resolve anchors. A
separate optional component export supplies named string values for display. Today the Markdown guest recognizes
checkbox markers, the Rust guest publishes written Rust types as `type`, and the CLI feeds source values to stored views
and computed properties.

Decisions 1, 2 and 4 establish anchor recovery, cache rebuilding and per-source stored views. Decision 8 establishes the
format component boundary. Decision 10 governs node path segments, and decision 11 defines the inputs available to
existing computed properties.

## Goals / Non-Goals

A reader can inspect a type and edit two different fields called priority without changing the source. Keep structural
kinds available to anchors, theme rules and formulas. Tag assignment commands, a general schema editor, required
children and actions belong outside this change.

## Decisions

### Resolve a declaration once per node

In `ardent-core`, identify a declaration by its defining tag ID and local property name. Keep the two parts distinct in
memory. Treat dots in qualified tag IDs as namespace separators and restrict local property names to a single segment
for these declarations. Persist the full declaration key for each authored value. Collect declarations from the type and
additional tags, visiting each base once per resolution. Tag order affects display alone.

Ship a built-in schema for `root` and `tag`. It defines the immutable type and optional tag set for nodes, the base list
for tag definitions, and the required RGB color for a concrete custom tag. Separate the fields describing a tag from the
fields it declares for its members. A red urgent tag can declare a priority for its members without requiring a red
checkbox. Validate reserved IDs, unknown references, cycles, duplicate declarations in one owner and incorrect value
types on load. Reuse the core RGB parser.

### Keep authored values in the existing per-source layout

Use an optional project config mapping for definitions. Here is the proposed example fragment. A leading hash marks a
tag in the interface. YAML references use the bare ID.

```yaml
tag-definitions:
  issue:
    base: [tag]
    color: "#888888"
    properties: {priority: integer}
  urgent:
    base: [issue]
    color: "#ff0000"
  review:
    base: [issue]
    color: "#0000ff"
    properties: {priority: integer}
```

Use a host-owned `@tags.yaml` entry in the existing directory for each source file. The leading `@` cannot occur in a
valid plugin name, so it leaves every existing view filename available. The file reuses the schema-1 view envelope with
an anchor, entry ID and creation time. For the existing “Send the report” node the entry's fields are:

```yaml
fields:
  tags: [urgent, review]
  issue.priority: 3
  review.priority: 1
```

The example keeps the deadline in its original view and uses a separate entry ID for the tags. The CLI recognizes the
host-owned file without enabling an extra plugin. Use the existing anchor recovery and locked save path. A repeated tag
contributes once in first-appearance order. Report multiple assignment entries resolving to the same node or values for
undeclared properties before offering edits. Preserve the authored data on validation failures.

### Keep the scanner interface compatible

Add an optional component interface for format tag declarations and per-node type refinements and typed properties. The
old scanner entry point stays usable. Interpret a legacy scanner's format name and kinds as its implicit declarations;
its file root follows the same naming rule. Keep bounds, per-call budgets and revision checks in `ardent-format`. An
invalid refinement must never associate a property with a different node. Share checkbox recognition between the
Markdown type and value producers; the same source marker determines both.

Use the derived structure's new schema version to record each node's resolved type. Rebuild previous cache files during
sync. Keep the public source-property projections that existing view plugins and CEL formulas read: for example, the
typed boolean checkbox state still reaches legacy consumers as the strings they expect. The deliberate Rust rename
applies to those projections too. Custom tag values belong to the stored node and do not enter the legacy source-only
projection.

### Edit by identity and render by label

Pass resolved rows and their stable edit targets from `ardent-cli` to `ardent-tui`. Reuse the property modal and
existing stale-edit checks. Include the declaration key, entry and anchor when saving a custom property. Format only the
label for display, using the shortest unique suffix across declarations on the node. Render each additional tag as its
own colored span after the ordinary or computed label, before clipping the complete row. Keep the existing theme and
selection marker for the node itself.

## Risks / Trade-offs

- Changing a display label during refresh could send a draft to the wrong field. Resolve the saved target again by
  declaration and reject stale edits through the existing editor.
- A redefined or missing declaration could make an authored value unreadable. Report its file and qualified key, and
  leave the YAML available for repair.
- A declaration rename changes the authored key. This task provides hand-authored examples; automated tag or declaration
  renaming is outside its scope.

## Migration Plan

Existing projects gain format type tags when their structure cache rebuilds. They need no custom tag files. Rebuild and
ship both format packages with the host. Document the Rust field rename and show how to update consumers, including
bracket access for a hyphenated key in CEL. Previous hosts can rebuild their own cache after a downgrade; projects using
custom definitions must use a host that recognizes their config key.
