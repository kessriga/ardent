# Design

## Context

`ardent-core` already resolves property declarations through a node's type and tags. Its project member decoder accepts
a shorthand type or a detailed mapping. The browser currently fills an absent `tag.final` row from the node's type in
`browse/properties.rs` and `tags/metadata.rs`. As a result, inspecting a function can show the final flag of the
plugin's `rust.fn` definition. TASK-44 requires those two subjects to have independent values.

## Goals / Non-Goals

Use the inspected entity as the owner throughout drafting, validation, saving and inspection. Reuse the anchor recovery
and project tag configuration paths. Source edits, new tag creation and new reference addressing schemes are outside
this design.

## Decisions

### Resolve the declaration and its value separately

Keep property identity and value policy in `ardent-core::tags`. Expose the `inherit-value` declaration on `#property`
and default it to true when absent from member metadata. Ordinary prototype traversal always supplies declarations.
During value lookup, the declaration controls whether prototypes can supply a value. Keep the existing precedence of
local values and explicitly targeted child defaults. A declaration's own fallback still applies when it has one.

Declare `tag.final` with a false default and `inherit-value: false`. Read a tag definition's own final flag, including
legacy extension permissions, on that tag. Use the same resolved value in the viewer and when authorizing a declaration.
A fresh concrete node needs no stored override. Apply the same value policy to `root.description`. For `tag.actions`,
retain the existing grant combination and deduplication rules. Hard-coding an exception in the action handler alone
would leave the viewer reporting the wrong value.

### Supply prototype values on project tags

A project tag definition accepts a `fields` mapping keyed by qualified project property names. Check each scalar against
its reachable declaration, including type and allowed values. Existing keys such as `description`, `actions` and `final`
retain their existing representations. A tag can inspect and edit its own field for either value of `inherit-value`,
including when the tag is final. Resolve inherited fields in the established prototype order. Prefer an explicitly
addressed child default and then an instance value over the prototype's value. Clearing a tag override restores the
value from the next eligible prototype.

### Keep the owner explicit

Carry a tag ID or the concrete node's anchored view entry and property name through inspection and editing. A draft can
target a concrete node without an entry yet. Allocate the entry on the first successful save. Resolve duplicate names
against this owner's own declarations, including project extensions on the same tag. Carry the owner with every edit
target so identical labels from a node and its tags stay independently editable.

For a tag, use the existing configuration editor in `ardent-cli::sync::definition_edit`. Write a project-owned member
under `tag-definitions` unless the tag already has properties in `tag-extensions`. In that case, append the member to
the extension so it follows the other properties in the viewer. Append additions to eligible plugin tags under
`tag-extensions`. Preserve YAML aliases, unrelated settings and installed packages.

### Extend the project tag view entry

In `ardent-core::view`, add an optional ordered `properties` mapping to the project tag entry. Reuse the project member
grammar. In `ardent-cli::sync::views`, validate declarations and their values together on the existing `@tags.yaml`
path. Keep plugin-owned view files on their existing contract.

One entry can contain the following declarations and values.

```yaml
properties:
  review-note: string
  priority: integer
fields:
  tags: [review]
  review.priority: 1
  "@self.priority": 3
```

Here `review-note` exists without a value. The entry's anchor identifies the owner of the two local declarations. The
reserved `@self.` prefix distinguishes their values from tag-qualified values and from assignment fields such as `tags`.
Tag IDs cannot start with `@`. Storing the values in `fields` preserves the existing field types, ordering and text
reference processing. A synthetic project tag would give a single node's declaration a project-wide identity and require
a second write.

Decision-1 defines how an anchor reattaches or becomes orphaned. Decision-2 makes structure rebuildable, and Decision-4
places versioned views under each source path. Move or retain the entire entry under those rules. Reusing the entry also
preserves its ID, creation time, tags, references and other fields. Distinguish an empty declaration from an empty entry
when pruning view data.

### Validate choices in one place

Keep the typed declaration validator in `ardent-core::tags`. Reuse ordered `allowed-values` for literals and fixed
reference choices. For references restricted by tag, store the tag condition itself and resolve candidates when editing
the value. For example, a node reference restricted to `review` can point to a node tagged `urgent` if `urgent`
contributes `review`. Use the reference type's existing identity and the transitive type/tag graph. Persisting a
snapshot of eligible IDs would miss targets created later. Validate the selected target again on save. Preserve existing
tag-ID values and static lists.

Apply Decision-1 to references in project configuration. Keep each readable marker in its field, default or list of
choices. Record the path, fingerprint and resolution status of each distinct target in the project's optional `refs`
list, just as a view entry does. Sync can then recover a target after the cache is removed. Write updated markers and
their metadata together under the project lock. When an Ardent source action verifies a path change, apply that mapping
to the config and view entries as part of the same recoverable action.

### Dispatch on the property viewer's subject

Declare the host-owned `@add-property` action on `#tag`, which also reaches concrete nodes through their type. Offer
execution in the property viewer for an eligible tag definition or concrete node. Keep it a project metadata action. In
`ardent-tui`, route `o` from the property viewer to its current subject. An inherited row under the cursor does not
redirect the operation. Open the owner's group, including an initially empty group, and place the draft last. Display
the new declaration's required fields and optional restrictions using the existing typed editors. Preserve declaration
order when the viewer refreshes. The outline retains its `o` binding for child creation.

## Risks / Trade-offs

- A stale draft could write to the wrong entity. In `ardent-cli`, re-resolve the owner and recheck finality, entry
  identity, name and constraints under the existing project write lock. Reject an ambiguous anchor, duplicate entry or
  changed target. Publish a successful edit with the existing atomic replacement path.
- A generic view reader could silently drop node declarations during sync. Round-trip a declaration-only entry through
  sync, a cross-file move, orphan recovery and cache removal. Read legacy entries and verify unrelated plugin views keep
  their existing representation.
- Some tests currently expect a concrete node to inherit its type's final value. Update those expectations alongside
  tests for the final type itself, explicit named child defaults and inherited actions. The active TASK-36 change also
  concerns action inheritance. Keep its source-action behavior and test it alongside the viewer action.

## Migration Plan

Read existing schema-1 files without requiring `properties` or `inherit-value`. Write the new keys only when a
declaration needs them. Adding the first local property changes one project's tag view file. Earlier binaries use a
strict view-entry decoder and can reject a file with the new key. Retain the project data and use a reader supporting
the extension when reopening it.
