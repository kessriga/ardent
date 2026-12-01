# Design

## Context

The Rust query already captures generic parameters, inputs and explicit returns. The query engine uses the same preorder
to number scan results, tag values and properties. The format host checks parent indices, sibling order and source
ranges. Project tag assignments, by contrast, are stored view entries that sync resolves against an outline after
scanning.

Decisions 1 and 10 govern node paths, fingerprints and repeated sibling names. Decisions 2 and 4 separate project data
from the rebuildable cache. Decision 8 puts parsing behind the format component interface. These boundaries let project
tags describe a node without giving a format plugin access to project config.

## Goals / Non-Goals

Keep the source scan reproducible from the component and the source bytes. Give readers and stored views a consistent
outline after resolving tag assignments. Editing Rust, creating actions and building an interactive schema editor belong
to other work.

## Decisions

### Check permission at the definition being extended

Keep child names and both permissions with the existing definitions in `ardent-core::tags`. The two properties describe
the tag entity. A format type can supply values for them without inheriting a custom color or changing its base. Reading
a node carrying that tag does not turn the permissions into editable Boolean values on the node.

Use `tag-definitions` for the owner’s declarations and an optional `tag-extensions` map for additive user declarations.
This makes an attempted extension distinguishable from a reserved tag redefinition. Check child and property additions
separately. Reject changes to an existing declaration or its permissions through an extension. A closed base can still
contribute its members to a derived tag. The derived tag owns any members it declares itself.

Default both flags to true for project definitions. Owners can declare initial children and properties even when they
close both flags. Keep the existing reserved-definition behavior for older components and built-ins without explicit
permissions. An open tag can grant either permission explicitly. Never infer the effective permissions of a whole node
by combining its tags.

### Build Rust function parts once

In `guests/rust`, describe the five names and map parser fields to their preview ranges. Preserve generic and input
nodes within their lists, the return arrow with its written type, the whole where clause and its nested items, and
nested items inside the body. Use an empty in-bounds range at the natural syntax position for an omitted part. A written
`()` or `{}` retains its real range.

Perform grouping before enumeration in the shared scan/collect path in `guests/engine`. Synthesizing extra rows only
during rendering would shift the indices used for properties or leave sync and the browser with different node paths.
Keep the Rust-specific field rules in the Rust guest. In `ardent-format`, load the layout through an optional component
export and check the plugin’s contributions after resolving the node’s immutable type. Keep range and nesting validation
in place. Extend the verified declaration cache so a warm load sees the same permissions and names as a cold load.

### Compose project children after resolving their parent

Keep plugin results in the existing source structure cache. In `ardent-cli`, resolve each authored tag assignment
against its parent node and use `ardent-core` to compose that node’s effective children. Visit the type first, then
assigned tags in stored order, with bases before their derived declarations. Reuse an existing named direct child.
Append missing names once, in declaration order. Preserve existing source paths and plugin indices. Use an explicit
association to the original source index when passing values, edit targets and selection into the combined outline.

Use a distinct origin for a child supplied entirely by a project tag, with immutable type `root` and no source span. Its
declared name supplies its node path. For anchor matching, use the existing fingerprint rule on empty content and the
existing ambiguity handling from decision 1. Never select unrelated source bytes for its preview. Rebuild the effective
outline from declarations and valid assignments after config or view changes, including when sync skips the source scan.
Use it consistently for navigation, anchor/reference resolution and outline consumers. Process assignments to derived
children only after their parents exist, bound expansion and keep unresolved entries for a later sync. This avoids
persisting a second, editable copy of an empty child.

In `ardent-tui`, render a source-less selection with an empty preview. A synthetic project child and an omitted Rust
part look alike in the preview, but only the Rust part belongs to the format scan.

## Risks / Trade-offs

- A source-less name that matches an existing sibling could otherwise rename source nodes. Match named children before
  appending, and keep decision 10 numbering for ordinary anonymous or repeated source siblings.
- Empty inputs can share fingerprints. Retain the current exact-path preference and ambiguous-match handling. Test two
  functions with identically named empty children.
- A config-only change can leave cached tag results stale. Exercise cold sync, warm sync, tag removal and a complete
  cache rebuild with the same example.
- A parser change can silently attach an old property row to a new child. Verify types, visibility and bounds on named
  descendants using the packaged guest.

## Migration plan

Ship the rebuilt Rust package with the host and update the README, example project, snapshots and specification examples
together. The changed component digest triggers a rescan. Existing exact node paths in user-authored rules may need
editing. The 0.0.0 change includes no path migration.
