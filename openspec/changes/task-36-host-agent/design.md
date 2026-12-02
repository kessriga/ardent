# Design

## Context

Decision 12 assigns all agent source writes and sync to Ardent. Decision 8 places format plugins behind a WebAssembly
component interface. Decision 7 describes how sync handles syntax errors. TASK-30 already has a project lock, revision
check, tag and format resolution, and a checked source writer in `ardent-cli`. The current writer's success condition is
one new direct child. A property edit has a different success condition.

## Goals and non-goals

The outline and agent share the action contract. Plan approval applies to the hosted agent. A reader can still invoke an
individual action directly. TASK-33 can later contribute commands as plan steps. Parameter insertion and editing the
function body need separate actions.

## Decisions

### Host Codex behind project tools

Start the local Codex App Server from `ardent-cli` over standard input and output. Use its account status and managed
ChatGPT browser login. Codex owns credential storage and refresh. Ardent never needs to open the credential store or
save tokens in the project. The terminal UI in `ardent-tui` owns the request, sign-in status, plan modal and step
results. Keep the event loop responsive while the CLI handles the session.
[Codex App Server protocol](https://learn.chatgpt.com/docs/app-server)

Bind “here” to the selected file, node path and revision when the reader submits the prompt. Give the agent the outline
for navigation and action discovery. For reasoning, let it list project-relative source paths and read complete files on
demand across the open project, including callers, tests and files for which no format plugin supplies an outline.
Resolve reads from the project root using the project's file boundaries and exclusions, independently of format matching
or a successful scan. A read grants no source action. If an edit target is ambiguous, ask before presenting a plan.

Start with local agent commands disabled. Verify the supported runtime can expose only the intended project tools,
including when user settings would otherwise enable shell, patches, hooks or external tools. Keep host process handles
and project credentials out of the model's tools. Treat an unsupported runtime configuration as a session-start failure.
Authentication alone does not establish this boundary. A direct model API integration would require separate Platform
credentials.

### Let the host execute the plan the reader saw

Use the same structured plan for display and execution. Keep the request, ordered steps, approval and results in memory
in the CLI session. Use plain action data from `ardent-core` for the verb, target, ordered arguments and constraints. A
target can be an observed node path at its revision or the result of a specific prior step followed by a named child.
Resolve that reference only after the prior step commits and syncs. The agent cannot turn arbitrary returned text into
an instruction.

For example, the modal for the sample project would show:

```text
Target: rust/shift_log.rs#mod log/impl Entry

1. create rust.fn reset       on the selected impl
2. set declared-type u32      on the return child of the function from step 1

Accept this plan?   [Yes]   [No]
```

Only the reader's Yes on this modal releases this plan. No, Esc and session close discard pending approval. Execute one
step at a time through the project host. Consume approval once. A changed plan goes back to the reader. Pin revisions
observed during planning and advance a file's expected revision only to the known result of the plan's own write. Never
silently adopt an external edit. Release the project lock between steps. Keep completed writes on failure and
distinguish rejection from a committed write awaiting sync.

### Extend discovery and preserve the existing create interface

In `ardent-core`, represent distinct create and property grants, with the property's declaring type and name. Include
the verb, ordered parameter names, types, required flags and value constraints in runtime signatures. Keep terminal,
Codex and component dependencies out of core. The first property grants come from the Rust plugin. Existing project YAML
needs no migration.

In `ardent-format` and the component interface, add optional support for property edits and richer action descriptors.
Continue loading scanner-only and create-only packages. For legacy create descriptors, expose the known string argument
types, required flags and only the constraints the component declares. Update the packaged Rust plugin to advertise the
actual identifier and property constraints. Preserve the existing noninteractive create invocation and the inline Create
child workflow.

### Set the property at its source

In `guests/rust`, use the selected declaration and its syntax to locate the modifier or return type. The five function
parts already have stable paths. For an omitted return, resolve the zero-width position after the parameters through the
owning function. For a written return, replace just its type. Parse the submitted argument as a single property value.
Do not compile the file, check return expressions, infer a body or insert a placeholder.

In `ardent-cli`, reuse the current project selection, package verification, lock and file publication path. The plugin
supplies a replacement range and bytes. Check the range against the allowed property location, preserve the surrounding
bytes, rescan, and check the same target and requested value before publishing. Retain the existing direct-child check
for create. Preserve file metadata and concurrent-edit checks in both cases. Read back the source revision and result
node path for subsequent steps.

## Risks and verification

- Codex versions and inherited settings can change tool availability. Exercise a real signed-in session with local
  commands disabled before treating the integration as supported. Demonstrate confinement for alternate paths, inherited
  handles, subprocesses, Git metadata and project configuration.
- A hidden return child has no written type range. Exercise both insertion and replacement around attributes, comments
  and where clauses. Verify the path, resulting value and surrounding bytes.
- A failure between steps leaves a partial result. Show the successful step and its path, then the failing step and
  reason. Retrying sync for a committed edit must never replay it.

## Migration

Ship the optional host interfaces and updated Rust package together. Check older installed packages with the new host.
The agent entry point requires a compatible local Codex runtime. Readers can continue ordinary outline work without
configuring one.
