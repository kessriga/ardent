# Design

## Context

Decision 4 gives Ardent ownership of view files and the view plugin ownership of its fields. Decisions 3 and 8 describe
WebAssembly components and host limits. Decision 11 chooses CEL and requires bounded evaluation. TASK-32 extends these
contracts to a value supplied independently of the source format and view.

The current Markdown task guest accepts existing text on read and calls `jiff::civil::Date` on edit. The current
computed guest calls a format function with a node index. A result such as tomorrow's date has no node index. The
proposal therefore adds a value argument to the set of calls CEL can make.

## Goals / Non-Goals

Keep storage, validation and evaluation separate. Reuse the view entry's edit binding, the host's component checks and
CEL's input tracking. Limit the first operation interface to pure, unary operations over one declared type. Leave
command discovery, permissions and write-back to TASK-33. Keep package resolution local to installed copies.

## Decisions

### Resolve the selected packages once per project load

The following fragment belongs to the bundled `markdown-task` manifest.

```yaml
dependencies:
  markdown: format
  datetime: value
writable_fields:
  deadline: date
```

The mixin's `deadline` declaration uses `value-type: datetime.DateTime`. The existing `date` edit hint selects the text
editor. The declaration identifies the validator. Older manifests can still use the hint with String.

In `ardent-core`, extend project configuration with optional `value_plugins` alongside `formats` and `views`. In
`ardent-format`, extend package metadata with the value kind and required names and kinds. In `ardent-cli`, use one
resolver in the plugin module for init, sync and the browser. Seed it from explicit selections. Follow the effective
manifest for each name, looking in the project first. Track the active path to report cycles and collect all direct
dependents for each row. Reject conflicting kinds. A visited package can have several dependents.

Keep explicit choices and the resolved set separate. Saving every checked row would turn automatic dependencies into
permanent selections on the second run. In init, Space toggles the explicit choice. A required row remains checked and
says who requires it. Distinguish an explicit choice on that row so the reader can keep it independently. Recheck the
selection against the current packages before publishing the configuration. Preserve existing settings and the current
missing-row behavior. A broken existing dependency must allow the reader to deselect its parent.

Use the resolved set for namespace checks, format discovery, view loading and value registration. Apply normal user
defaults to a required format with no project overrides. A bad project pin blocks fallback. Report the failing path,
continue independent work and preserve stored data. A verified view can display raw fields even if a required value
provider is unavailable. Reinstalling the provider restores validation on the next load.

### Let the component describe its type

Bundle `plugins/datetime/plugin.yaml` and `value.wasm` built from `guests/datetime`.

```yaml
schema: 1
name: datetime
version: 0.1.0
kind: value
component: value.wasm
```

Define a versioned WebAssembly interface in `wit/value`. The component describes its identity, local type names, ordered
fields with required flags and operation signatures. It parses stored text into fields, validates drafts and returns
canonical text, and applies an operation to a typed value. Use text fields for this first component. In `ardent-format`,
verify the package and exports, enforce resource limits and check the returned type, fields and operation signatures.
Reject duplicate declarations and ambiguous CEL function names. A conflicting provider must identify the conflicting
name and leave independent functions usable.

In `ardent-core`, extend `DeclaredType` to retain the provider and local type name. Keep the resolved field descriptions
as data. A display-only type name cannot carry validation or editor information. Follow the existing Range precedent for
showing a composite value stored as one scalar. Resolve the property through its owner and tags. In `ardent-tui`, draw
the declared fields and use the ordinary text editor with the provider's input hint. The CLI routes validation through
`ardent-format`. This keeps the runtime out of core and the terminal.

### Give the view and the type distinct jobs

The `datetime` guest reuses the Markdown task guest's Jiff parser and canonical spelling check. Validate ten ASCII
characters on submission, reject impossible dates, and use checked calendar arithmetic within years 0000 through
9999. Omit `time` for date-only input. Copy an existing optional time field through a step without interpreting it.
The guest can test that rule directly even though the editor only accepts dates.

The `markdown-task` guest continues to identify the checkbox, bind the row and check the entry's text fields. Move
calendar validation to the provider. On save, the CLI rechecks the target and provider, validates the draft and the
final field, and uses the existing locked view writer. This prevents a stale edit from replacing another entry's value.
Keep raw text available on read. Rejecting legacy text at the entry boundary would hide the row needed to correct it.

### Pass typed values to CEL

Use the qualified property key for a single resolved value. Preserve raw per-entry reads in `views` because older
formulas use them and a node can have several entries. Track the supplying view as a dependency of the typed lookup. For
a missing value omit the key. Defer invalid or ambiguous input errors to the typed read so unrelated formulas can still
run.

```cel
nextDate(node.properties["markdown.task.deadline"]).date
previousDate(nextDate(node.properties["markdown.task.deadline"]))
```

Extend `wit/computed` and `guests/computed` with typed operation signatures and a separate value call. Preserve existing
node function calls. Carry type identity through nested calls and check it at the boundary. A string or an arbitrary map
with a `date` key cannot stand in for the declared value. The first expression returns text and the second returns a
DateTime. Validate a computed result against its declaration before displaying it.

The `ardent-format` host charges component work and input sizes to the formula and document budgets, including nested
calls. Supply only the argument and operation to the value guest. It needs no view writer, clock or file access. Refresh
inputs when a declaration, view entry or effective provider changes.

## Risks / Trade-offs

- A package changes while init is open. Recheck under the existing package and project locks before saving.
- A required package is corrupt. Name the dependency chain and the effective copy so the reader can repair the pin.
- A plugin traps or returns malformed data. Reject that result, clear stale computed output and retain the saved text.
- More than one view entry supplies a deadline. Report ambiguity on a typed read and keep each entry editable by ID.

## Migration Plan

Ship the new host, computed guest, datetime package and revised Markdown task package together. The standard installer
refreshes bundled user copies. Existing project pins continue to take precedence. During `ardent update`, verify the
incoming dependencies before publishing a replacement. Reuse a compatible user copy or install a missing bundled
dependency in project scope first. An interrupted update can safely retry using the existing package recovery path. Init
only changes enablement.

Existing project choices remain explicit. Existing deadlines need no rewrite. To roll back, restore the previous binary
and matching packages and revert any new plugin type declarations or explicit `value_plugins` settings. Date-only view
entries remain readable by the previous Markdown task package.
