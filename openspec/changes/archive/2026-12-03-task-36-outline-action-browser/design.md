## Decisions

Use the inline editor’s property visibility and edit targets to decide which nodes receive the gray arrow. A folded list
already exposes each member when expanded, so reserve wrapped reading for scalar values.

Keep the shared action discovery service. Present its result as a read-only tree under the selected node path. Shorten a
target only when the node path identifies it as a descendant of that selection. Keep the existing source-edit and
approval flows separate from browsing.
