# Design

## Context

TASK-20 supplies ordered source properties for the current outline. The Markdown format plugin already recognizes both
checkbox states. A plain list item has the same node kind as a checkbox and lacks the `checked` property. The browser
currently caches source properties by source and format hashes and checks the outline length.

Decision-3 defines the stored view component and its `check` and `summary` calls. Decision-1 defines anchor resolution.
Decisions 2 and 4 put stored entries outside the rebuildable cache and give the host ownership of their anchors. The
dashboard spike exercised the base component interface. The production package inventory recognizes view manifests, but
the document loader currently calls only format plugins.

## Goals / Non-Goals

Implement the read path from a schema-1 view entry to an inline row. The fixture supplies the first entry. TASK-22 owns
the interaction for creating or editing it.

## Decisions

### Let the view plugin decide which properties to show

Add an optional, versioned inline-properties export alongside the base stored view interface in `wit/`. Pass one entry’s
validated fields, the format plugin name, and the target node’s ordered source properties. Return ordered named display
values with the existing inline visibility flag. A plugin without the export still implements the base interface. Keep
`summary` available for its original purpose. A free-text summary cannot reliably supply named fields or identify
checkbox items.

Build the `markdown-task` guest under `guests/` and package its component and view manifest under
`plugins/markdown-task/`. Its `check` accepts an absent deadline or a deadline supplied as text. Its inline export
returns the stored text when the format is Markdown and `checked` is true or false. Reading the format plugin’s result
covers all checkbox syntax it supports.

### Keep the host responsible for files and node identity

Use plain view entry and anchor data in `ardent-core` alongside its outline and YAML types. Preserve typed plugin fields
and their order up to the guest boundary. Keep Wasmtime bindings and package checks in the existing host crate,
`ardent-format`. Apply the component resource limits and restricted host capabilities from decision-3. The guest
receives data from the host and needs no filesystem access.

In `ardent-cli`, use project view enablement and installed package lookup to load the selected component. Read the
schema-1 view file for the source and plugin, validate the fields through the guest, and use the host’s anchor
resolution rules to identify the node. An entry’s node path and fingerprint persist across runs. Its index in
`NodeProperties` is valid only in the current outline. Leave unresolved entries available for the host’s orphan
handling.

An unchanged sync can reuse a successful package check and a successful view file check. Key the first by the manifest,
component and interface. Key the second by the view file bytes, component and field-validation interface. Store these
disposable records under `cache/verified/`. A document load still obtains normalized fields from the component.

### Combine properties when loading the open document

Obtain the source properties first. For each resolved entry, pass only that node’s source properties to the view plugin.
Append successful contributions to a separate copy of the document’s display properties. Keep the existing source-only
cache independent of view files and view enablement. `ardent-tui` can consume the resulting `NodeProperties` through its
existing document interface.

## Risks / Trade-offs

- A list insertion can change which item occupies `item.2`. Use the accepted path-first rule. If the path still exists,
  the item at that path receives the deadline. If the path disappears, look for the fingerprint in the outline.
- A view file can change while the Markdown bytes stay identical. Read the current view data on document load and after
  a sync that changes it. Preserve both the source property cache and the original entry on a validation error, and
  report the error as decision-3 requires.
- Removing a package can leave enabled settings and a valid view file behind. Omit its contribution and retain both the
  stored data and the format plugin’s rows.
