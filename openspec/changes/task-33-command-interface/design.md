# Command execution

## Context

The Commands outline reads language server manifests. The rename shortcut collects input and previews a workspace
action. The datetime provider already supplies pure calendar functions and a property prototype. TASK-53 made project
dates and Markdown deadlines inherit that prototype. Decisions 8, 11 and 12 establish the component boundary, pure CEL
evaluation and host control of edits.

## Goals / Non-Goals

Use one selection and argument contract for all callers. Keep the terminal responsive during plugin interaction. Keep
existing action grants, editors and storage formats. Leave other workers on their current execution model.

## Decisions

### Preserve the identity of the target and of the command

In `ardent-core`, represent a target as a node or a property on a node. Keep the node path, revision and qualified
property identity with the request. In `ardent-cli`, retain the resolved edit target, including the original value and
writer, on the host. A short label such as `due` cannot distinguish two declarations on the same node.

Use a typed command reference in `ardent-core` so the command and action named `rust.rename` can coexist. The reference
kind selects the declaration. Prefixes belong to presentation. Preserve action IDs in existing grants. Resolve
membership from the selection's base and tags, deduplicate by qualified command ID and intersect with the current target
and permitted actions. Keep unavailable declarations inspectable in the catalog.

### Keep effects behind the action host

Represent `Formula` and `Operation` separately in `ardent-core`. A formula uses the existing pure CEL environment.
Validate an operation as one registered call with arguments. Reject nested effects, arbitrary programs and unknown
functions. The action host in `ardent-cli` resolves the implementation and invokes it only at execution. Command code
can coordinate multiple actions. Each must pass its own checks.

Use the existing structural action signatures and outstanding properties for creation. For rename, the `r` shortcut
opens the new-name prompt before contacting the server. After submission, resolve the action offer and use the existing
language server preview and workspace review. A formula cannot negotiate with a server or approve a write.

### Reuse the property editor for date changes

The datetime package contributes two command references on `#datetime.date-property`. Each command computes one
candidate using the provider's existing calendar code. Submit that value for the selected property through the same edit
action as manual entry. Route it through `save_edit_with_result` in `ardent-cli` for the correct project or stored view
writer. Dedicated date actions would duplicate permission and stale-value handling. Keep calendar logic out of the host
and command effects out of the pure provider interface.

### Suspend interactive plugin commands

Define a command interface in WIT alongside the existing plugin contracts. In `ardent-format`, instantiate command code
with asynchronous Wasmtime calls. Keep interactive imports separate from scanning and formula evaluation. Let a guest
ask for typed input, present a result, request confirmation or request review of a proposed action. The guest receives a
response at the call site. It need not store a continuation or manage a thread.

In `ardent-cli`, drive the pending invocation as a future. Send interaction requests to `ardent-tui`, which owns the
prompt, result display and review. Release locks before waiting. Resume only the invocation that issued the request. Use
host-held candidates for review. Bind approval to the target, inputs, revisions and exact edit. Recheck them on commit
through the existing action host. A generic yes answer cannot authorize a different edit.

## Risks / Trade-offs

- A plugin can stall or fail during interaction. Bound execution, cancel pending requests on shutdown and discard
  unapproved candidates. Report any actions that already committed.
- Permissions, plugin availability or values can change during a prompt. Recheck them at invocation and before writing.
- A date may be valid while its successor is outside the supported range. Return the provider's diagnostic before
  submitting an edit.

## Migration Plan

Ship the host and updated bundled packages together. Keep existing agent action requests and stored dates intact. Update
the Commands outline, examples, glossary status and host declaration guide with the implementation.
