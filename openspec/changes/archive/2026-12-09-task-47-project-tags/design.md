# Design

## Context

The assignment editor in `ardent-tui` already appends to a node's writable tag list. In `ardent-core`,
`TagDefinitions::assignable_tags` enumerates project tags, while `tag_names` includes built-ins and resolved plugin
tags. The CLI has a full-catalog mode in `sync/tag_definitions.rs`. It knows each package's name when loading
declarations, including view mixins that share a format plugin's namespace.

Decision-1 governs anchors, Decision-4 keeps project configuration and per-source views as durable data, and Decision-12
gives the trusted host responsibility for approved agent writes.

## Goals / Non-Goals

Use one resolved catalog for browsing, type selection and assignment, and one host operation for project tag creation.
Keep plugin discovery in the CLI and format host, terminal input in the TUI, and declaration validation in core. See the
[proposal](proposal.md) for scope.

## Decisions

### Resolve identity before drawing the tag outline

Request the full catalog when opening Tags or completing a name. Build it from enabled packages and project definitions,
including declared tags with no instances. Scanner-only formats can contribute implicit kinds that the existing catalog
discovers from outlines. Carry the supplying package name and kind from the CLI into core catalog entries. An extension
keeps the origin of the tag it extends. Inferring origin from the first dotted segment would group `markdown.task` with
the wrong package.

Use a catalog outline in `ardent-tui` with group rows and declaration rows keyed by full ID. Reuse folding, selection
and the declaration inspector. Keep the source outline's position when returning. Dispatch `o`, property edits and `d`
against the selected catalog row. A catalog command can later call the same entry point as the configurable `T` binding.

### Resolve a project tag through its chosen type

Give the project tag definition in `ardent-core` a type ID that defaults to `system.tag`. Follow that edge and its
contributing tags in the existing declaration traversal, including cycle checks across both kinds of edge. Keep type
separate from additional tags so inspection can identify the chosen type and deletion can replace that edge. Accept
resolved IDs in the assignment writer and list editor. Leave plugin ownership of values, source node identity and
existing action permission checks in force.

A creation draft starts with the proposed name. Accepting or changing the type recomputes outstanding required fields
using the chosen declaration chain, defaults and validators. Reuse the child draft's field interaction. Store values
under the owning declaration's qualified key. The catalog starts a definition-only draft. A node draft also carries the
selected node's anchor for assignment.

### Keep typed input separate from the highlighted choice

Extend the shared dropdown behavior in `ardent-tui`, including the child-type selector that draws its own choices. Keep
the eligible values, search text and selection separate. Match across the entire eligible set before limiting the
visible window. Format tag labels as `#` plus the full ID and strip one optional marker for matching. Preserve existing
field-specific eligibility and display. Use `nucleo-matcher` to score partial words across qualified names. Keep
declaration order for equal scores and empty searches.

Use `browser.dropdown_visible_rows` in the personal settings parsed by `ardent-core`, with a positive integer default of
seven. A smaller pane shows fewer rows. Give a focused dropdown first use of Ctrl+j/Ctrl+k and arrow keys, so pane
navigation cannot consume them. Plain printable letters edit the search. The tag assignment and add-property name fields
put an explicit Create choice first for a valid unused name. Add Property opens an empty name field in the configured
editor and searches declarations by qualified or local name. The host loads enabled package declarations, project
properties, computed rules and stored node declarations. Selecting a suggestion copies its definition onto the current
owner. The existing config and per-source writers store the copy with its original type. A copy of an action-valued
declaration stores ordinary data and grants no actions.

### Publish a project edit once

In `ardent-cli`, use one preview and save path for definition creation. Inline create-and-assign also prepares the
node's tag view entry. For the hosted agent, expose a project-targeted creation step through the existing plan preview
and approval boundary. Bind the name, type, values and relevant revisions at review. Revalidate under the project lock.
Creating a definition alone produces no source edit and needs no assignment target.

For rename and delete, scan typed uses in project declarations and extensions, child defaults, and stored view entries,
including detached and orphaned values. Follow tag IDs and declaration ownership in scalar and list values, choices,
grants, assignment lists, saved field keys and owned-empty markers. Treat ordinary strings and same-named declarations
on other owners as separate data. Account for values saved under inherited declarations that lose their last path
through the deleted tag, so reusing the name cannot restore retired state. Preserve values still supplied independently.

Count affected places for the deletion preview. Count a stored entity or declaration once even when several of its
fields change. Exclude the definition being deleted and purely inherited rows with no stored use. Remove direct uses and
values owned by retired declarations. Replace only direct type references with `system.tag`. Rename remaps the same
identities to the new ID. Check the complete affected set again at confirmation, including newly added uses. If it
changed, show a fresh preview before publishing.

Reuse the locked, recoverable config and view write path used by `sync/views/choice_edit.rs`. Prepare and validate the
complete edit before writing. Retain the recovery record through the last file replacement. A retry or interrupted sync
must preserve unrelated changes and converge on the reviewed edit.

## Risks / Trade-offs

- A tag name can prefix another qualified ID. Resolve the declaring owner before rewriting a key such as
  `team.issue.priority`. Text substitution could corrupt a different declaration or a literal String.
- A terminal can deliver Ctrl+j as Enter. Keep the arrow keys available and handle the distinct key events wherever the
  terminal supplies them.
- The active task-36 change also modifies the built-in hierarchy requirement. Reconcile its wording with the current
  main spec at archive time so archive order cannot restore mandatory colors or fixed project tag types.

## Migration Plan

Read an omitted project tag type as `system.tag`. Write the chosen type in existing project configuration and keep node
assignments in their anchored view entries. Reserve the `system` namespace in the host and plugin catalogs. After
updating plugins, run `ardent migrate-system-tags` to rewrite the old IDs in project declarations and host-owned views
under the project edit lock. Validate the candidate before publishing any file. Keep literal strings intact and report a
collision before writing. Run `ardent sync` to refresh derived structures.
