# Design for property edits

## Context

The viewer formats most fixed choices as one comma-separated preview in `ardent-tui/src/inspector/folds.rs`. Individual
choices can themselves contain commas or look like references. The typed declaration in
`ardent-core/src/tags/definition.rs` already contains the original values. The CLI's declaration validator already
visits configured values and stored tag entries before changing certain restrictions. A rename also needs to update
those records.

## Goals / Non-Goals

Give a property one meaning across the viewer, inline editing, pickers and persistence. Work within existing action
permissions, edit targets and anchor rules. This change covers fixed choices, assigned tags and lists declared by a
project. A computed list of action grants or eligible targets remains the provider's responsibility.

## Decisions

### Resolve a value and its owner together

`ardent-core` resolves the qualified declaration separately from the value provider. For an inheriting entity, a read
follows the existing type and tag precedence. On first edit, copy the effective value and write the result for that
entity. For unset, write ownership of an empty value directly. A false Boolean, zero and an explicitly permitted empty
String remain typed values. The owner of a declaration can still rename choices used in locally owned values.

Compute the effect of an inheritance flag edit across existing entities, including those without a view entry. Disabling
inheritance detaches every linked entity, even one whose provider currently supplies no value. Preserve existing local
values and applicable explicit defaults. Copy the effective value when detaching a required property. Before enabling
the flag again, account for entities constructed while it was off. Reopening an outline or rebuilding its cache does not
construct new entities for this purpose. Use anchors and fingerprints to carry ownership across sync (Decisions 1, 2 and
4).

### Edit typed items in the property viewer

The viewer unfolds a writable list into typed rows. `o` appends at the bottom of the nearest enclosing list when used on
its header or anywhere inside it. On a writable item, `e` edits and `d` removes it. Each save uses the existing list
writer, with the original position of each item so duplicates retain their identity. Tag and Reference items use the
existing pickers. Changing a Reference choice updates uses to point to the selected target. Outside a list, `o` still
declares a property.

The declaration's name is writable for project and node-local properties. A rename moves the key and its stored uses
under the existing project write lock. Exact qualified keys distinguish project declarations. A node-local key also
belongs to one entry ID. Reject a conflicting name before publication.

`ardent-core` represents unset as a property action and checks the selected property's writability and required flag.
Both TUI entry points dispatch the same action. `ardent-cli` routes it to the property's existing writer. Use the owning
plugin's edit contract for plugin-backed or source-backed properties and retain its permission, validation and revision
checks. Do not equate an empty input string with an unset command. Removing a named child default from configuration
remains a separate edit from unsetting the resolved value on an entity.

### Store project-defined lists as typed sequences

Use schema 2 to declare a list with `value-type: list<integer>` or the corresponding scalar type in angle brackets.
Persist its items in a YAML sequence. Keep order, duplicate items, numeric values and literal String text. Use a JSON
array where creation or action arguments require a text representation. Both formats preserve item boundaries.

A list's fixed choices restrict individual items. Each occurrence counts as a use during replacement. A required list
needs at least one item. Tag and Reference items use the same eligibility rules as their scalar counterparts. Capture
references by node identity in tag fields, named child defaults, and node values. Each String item stays literal.
Editing a list instance copies the current list and detaches only that instance from its provider.

### Preview effects before publishing

`ardent-cli` collects uses by qualified declaration and anchored owner, including project tag fields, named child
defaults, live and orphaned view entries, and fields hidden after removal of a tag. Follow reference identity for
Reference choices and compare typed literals for other choices. Inherited readers see the updated provider without
acquiring independent copies. Count stored uses for replacement and distinct linked entities for an inheritance warning.

Keep fixed choices separate from computed target eligibility. A missing or empty fixed list adds no membership
constraint. A computed selector with zero legal targets stays empty. When adding the first fixed choice, use distinct
saved values to identify which uses need a replacement. Preserve each remaining choice's origin when applying
replacements. Validate the proposed declaration, surviving choices and replacements before publishing.

The TUI displays the CLI's actual effects. The writer locks the project and rechecks the affected set, versions and
values, including uses added since the preview. Require a fresh preview if those results changed. Reuse the repository's
journal and replay approach for multi-file edits. Record enough information outside the rebuildable cache to finish once
after interruption and to detect competing file edits. A sequence of independent successful writes cannot provide that
guarantee.

### Keep ownership with its existing project record

Store a sparse `owned-empty` list of qualified keys for cleared values beside the owner's existing fields in
configuration or an anchored view entry. A populated field already records ownership. A key may occur in only one of
those places. A list made empty by either unset or removing its last item must round-trip with the same meaning. Use the
existing anchor record for otherwise unwritten nodes when detachment requires one. Avoid writing a record for each
inheriting read.

Write schema 2 to config or view files that record owned empty values. Continue to read schema 1. Multi-file property
edits use schema 6 of the existing `.pending-reorder.yaml` recovery file to record revisions and intended contents.
Format plugins declare which source properties can be unset and supply the source edit. Stored view plugins validate the
remaining fields through their existing check operation.

## Risks / Trade-offs

- A flag change on a widely used tag can affect many files. Compute the real count and finish checking the affected
  entities before offering confirmation. Abort when a required scan or read fails.
- Hidden fields can outlive tag membership. Resolve their stored keys against the declaration, including during
  reference reconciliation. Repeated tag assignment must reveal one value. A still-reachable declaration stays visible
  through another tag or type.
- Fixed choices previously treated `[]` as a ban on all selections. Update creation, ordinary editing, action submission
  and picker tests together. Preserve required checks and independent target constraints.
- Legacy enum restrictions with no uses still need their authored order. Reuse the typed list; preserve Reference
  fingerprints, including unselected choices, and preserve literal strings byte for byte.

## Migration Plan

Read existing files without rewriting them on open. Treat an existing populated field as owned. Use the existing
inheritance flag and lookup rules for absent legacy values, and preserve independent values when a flag is later
enabled. Document the deliberate change for legacy empty fixed lists. Write the approved ownership representation only
when needed. Use the existing unknown-schema rejection for older binaries and exercise recovery with a cleared cache. A
downgrade after new-format writes requires a consistent pre-edit copy of the affected project data.
