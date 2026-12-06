# Design for sibling reordering

## Context

Decision 12 grants the host authority to publish a structural source edit. Decisions 1, 2 and 10 describe anchors, sync
and positional node paths. The old address `item.1` can still resolve after a swap, and two items can have the same
fingerprint. For a move Ardent executes, the requested permutation supplies information an ordinary scan lacks.

The deletion host in `ardent-cli/src/sync/actions/deletion.rs` already validates a candidate outline and tracks
displaced paths. Its set of paths can prevent a later agent step from targeting the wrong node. A reorder also needs the
destination of each affected node. Existing creation recovery in `sync/views/creation_store/receipt.rs` deals with a
single tag view. A reorder can affect several views, including incoming references from elsewhere in the project.

## Goals and boundaries

Use the same grant, format checks and publication path for keyboard, CLI and agent requests. A reorder changes the order
of children under one parent in one source file. Authored view files can span the project. Preserve ordinary sync
behavior for changes made in external editors and the existing rules for literal configuration keys. TASK-38 owns
reparenting, cross-file source publication and its recovery.

## Decisions

### Bind both ends of a move

Model the two directions and sibling node path in `ardent-core` alongside the existing action arguments. Public
discovery lists valid directions for each sibling at the reviewed revision. A sibling path supports first, last and
arbitrary placements in one request. A numeric index requires counting and a convention for whether to count the source.
A direction alone would need repeated approvals for a distant move. Use direction-only shortcuts where the adjacent
sibling is implicit.

Resolve both paths against the same action revision in `ardent-cli`. Include authored identities at numbered paths so a
swap of two byte-identical items with different saved data invalidates an earlier review. Require the source move grant
and plugin support. The parent stays the same and needs no receipt grant. An explicit placement already satisfied by the
current order can return the existing path and revision without touching disk. A request using the source itself as the
sibling is invalid.

Sync indexes the source files referenced by numbered paths under each saved view's content hash. Action discovery reads
the current view bytes before taking the project lock. An edit that adds an incoming reference therefore changes the
reviewed revision even when it occurs in another file's view. Execution checks the live revision under the lock.

### Let the format describe the boundaries

Add an optional sibling placement interface in `wit/format.wit` following the optional deletion export and Decision 8.
Pass the affected scanner indices in document order, the source bytes and the original and intended positions. The
format returns one payload range per sibling. Keep list delimiters and line endings at valid boundaries. When a move
crosses unoutlined source, leave that source with its surviving neighbors. For example, moving C before A in
`A, import, B, C` leaves the import between A and B. This preserves a trailing comma or final newline even when the new
last item originally occupied the first position. Scanner-only components continue to work.

Implement Markdown and Rust syntax rules in their guest packages. Account for Markdown section extents, quote prefixes,
list indentation, blank lines and end-of-file line endings. In Rust, include attached annotations in the payload and
preserve comma-separated list syntax. Check ordering rules such as the receiver's position even if a parser would accept
a malformed signature. Format support covers legal placements in existing nodes independently of which children a parent
can create.

### Verify the permutation before publishing

`ardent-format` decodes bounded guest results. The CLI host constructs the candidate from original slices and validates
all ranges, payload and boundary bytes. Rescan the candidate and walk the two outlines in the expected order: remove the
selected child from the old sibling list and insert it immediately before or after the named sibling. For each
corresponding node verify kind, type, content and parent correspondence, accounting for syntax at the approved
boundaries and aggregate ranges of ancestors. Require every old node to match exactly once. Preserve all unrelated
bytes, even those with no outline node.

Build an old-to-new node path map from these pairs, including displaced siblings and descendants. Position in the
verified permutation distinguishes repeated labels or identical subtrees. In `ardent-core::view`, remap original anchors
and references simultaneously, once per original link, so that exchanging A and B cannot map both entries to A. Preserve
entry IDs, authored values, existing uncertainty and restriction ownership. Use the existing reference parser, update
inline paths and stored reference metadata together, and regenerate backlinks. In `ardent-cli`, enumerate affected
authored views, including disabled plugins' data, before ordinary exact-path resolution.

### Publish source and saved data as one recoverable action

Use the project lock and revision-checked replacement in `ardent-cli`. Under the lock, recheck source bytes, active
plugin, both identities and permissions. Prepare all affected view updates against their original bytes and check
writability and revisions before any source replacement. Preserve concurrent changes outside the approved inputs. When
no authored data changes, the existing single-source commit and sync suffice.

If several files participate, stage exact intended view updates and persist recovery information outside the rebuildable
cache before publishing. The private `.ardent/.pending-reorder.yaml` record stores the verified path map and the
original and intended revisions of the source and each affected view. Stage the source replacement first so the schema-2
record can name both the original file and its replacement by volume and file ID. Compare that identity and the content
hash during recovery. Earlier schema-1 records carry only the hashes. Preserve file metadata when publishing a changed
view and during the subsequent sync. Recover committed work before ordinary sync or another source action. Skip an
output that already matches its intended revision. If a third revision appears, preserve it, report its path and retain
the record. A precommit rejection must leave the original data intact.

For a byte-identical swap, source hashes alone cannot establish commitment. Use an explicit durable commit decision for
this branch before publishing any changed views. An interrupted, committed action can then finish matching staged view
updates exactly once. An all-identical swap without authored updates still has a positional result for selection and
subsequent approved steps. Never replay a move to recover view data. Report whether source publication or the equivalent
commit decision succeeded if a later step fails.

### Use the verified result in both interfaces

`ardent-tui` resolves the adjacent underlying sibling, skipping the selected node's descendants. Run the same host
action as the action picker; the direct keypress supplies the user's intent for that one move. Follow its resulting path
on sync and use the same path correspondence for expanded rows. Repeated keys operate on the newly selected node. An
unavailable adjacent placement does not jump over the neighbor. The explicit action picker can offer more distant
eligible placements.

`ardent-cli` binds both operands during hosted plan review. Keep its explicit approval gate and reuse its handling of
earlier step results and displaced paths. A later step must resolve to the node the reader reviewed or stop. Recheck at
execution, including when a previously approved step changed the revision.

## Risks and verification

- Positional labels and duplicate fingerprints can hide a wrong match. Test two distinct deadlines, identical sibling
  text, descendant tags and an incoming reference from another view.
- A source edit can parse successfully while changing ownership. Include Markdown heading adoption, block merging, Rust
  attachment and delimiter tests. Compare source bytes as well as trees.
- The check and the filesystem replacement are separate operations for external editors. Use existing revision checks
  and conflict reporting. Exercise interruption between each publication stage, repeated recovery and a conflicting view
  edit.
- A bulk discovery implementation that rescans every pair would slow single-key movement. For a shortcut, prepare only
  the adjacent placement. For explicit discovery, let the format certify interchangeable siblings in one call. For other
  groups, reuse the original parse and reuse a candidate scan when two consecutive placements produce identical bytes.
  Hosted review prepares only the action proposed in the plan.

## Property lookup

The inspector starts at the entity's type and each assigned tag. At every prototype it follows the type first and then
every listed tag in order. It collects each qualified declaration once. For example, `@set-property` inherits
`tag.final` through `#action` and `#tag`. An optional tag reference contributes declarations to this lookup. The
`required` setting governs automatic tag application during creation.

Keep root properties in the first group. For other inherited properties, visit the direct type first and then each
direct tag in order. The first of these that supplies a declaration gets its row. The qualified declaration retains its
original owner and edit target. Local, view and computed properties keep their own groups. Each dedicated inspector
groups its subject's properties by that subject's direct type and tags. Its first group stays visible without a
separator.

Make each top-level separator selectable with ordinary row navigation. Tab on an open separator or a property in its
group folds the group and selects the separator. A folded separator retains its tag name and ends in `...`. Tab on it
reopens the group and keeps the separator selected. Shift+Tab folds all groups with separators if any are open, or
unfolds them if all are folded. If a bulk fold hides the selection, move the cursor to the separator of the top-level
group that contained it.

Render every inline expansion without separators, including nested expansions. Use the same subject, property order,
values and edit targets as its dedicated inspector. For example, unfolding `#rust.fn` on two functions shows the same
tag definition. Each function’s written visibility and applicable actions belong to its own inspector. On a tag
application or a child-type choice, `p` inspects the reference itself. This preserves access to the application's
`required` flag or the choice's `enabled` setting and grants. For a concrete node’s `children` row, resolve only the
fixed children declared by its type or tags. A source child that satisfies a declaration remains inspectable there.

## Compatibility

Ship updated Markdown and Rust guest packages with the host. A missing optional export disables the action for that
format. Existing source and view files need no migration. Finish or reconcile pending publication with the supporting
host before switching to an older binary.

## Structural types and format mixins

Give structural format types, including the file type, the prototype `#node`. Keep shared declarations such as
`rust.vis-item` on `#tag`. Both inherit `tag.actions`. A WIT `declaration.tags` marker distinguishes the two roles
without changing the interface. Preserve the structural default for existing components and cached declarations.

The `#tag` prototype supplies `@set-property` in `tag.actions`. The `#node` prototype adds `@create-node`, `@move-node`
and `@delete-node` and selects the name edit as its default primary edit. Keep action membership separate from grants
for specific arguments. For example, `#tag` supplies the verb and `#root` grants the `root.name` target. Plugins and
project tags name each child type a structural parent permits. The host checks that grant and the plugin's insertion
offer for every creation. An empty set of grants permits no child type. A format can select a more specific primary
edit. Bind existing Markdown text and Rust documentation text to the optional String `node.content`. A container can
leave it unset. New creation signatures bind the `content` input to the same declaration. Continue to accept
format-local text bindings from existing components.

Render the resolved `tag.children` declaration on tags and structural nodes. Its value on a tag describes fixed
children. Its value on a node identifies the matching concrete children, including children supplied by a project tag.
Pressing `p` inspects the same declaration in either case. Display each property at its own row and use that row for
declaration inspection. A plugin or project can still declare a property named `properties`.

## Plugin tag names and stored deadlines

Use the pair of namespace and local name as the tag ID. A namespace can contain declarations from multiple packages. For
example, the Markdown format plugin owns `markdown.checkbox` and the `markdown-task` view plugin owns `markdown.task`.
Resolve a package's local references in its namespace. Use the package name as the default namespace for existing
plugins. Keep package names for plugin selection, view files and the CEL `views` map.

The `markdown-task` view plugin declares the mixin `#markdown.task` with `applies-to: [markdown.checkbox]`. Enabling the
plugin adds a prototype reference to the mixin in the `tags` of `#markdown.checkbox`. Every checkbox inherits the
optional String property `markdown.task.deadline` through its type, including checkboxes without a stored view entry.
The plugin sets `inline` and `show-when-empty` to true. A reader can set the first deadline from either the inline list
or the full property viewer.

Use the same rule for every writable view property. Opening the editor creates no stored field, view entry or file. On
save, validate through the plugin and recheck the target under the project lock. If one resolved entry from that plugin
on that node can take the missing field, fill it there. If none exists, create an anchored entry. Multiple candidates or
a stale target produce a diagnostic and leave the data intact. Canceling or rejecting a draft also preserves the
original state.

A populated row keeps its existing field and entry as its edit target. Two entries can supply different values under the
same declaration. Editing either changes only its own entry. Disabling the plugin removes its contribution from the
checkbox type and its instances and preserves the stored entries.
