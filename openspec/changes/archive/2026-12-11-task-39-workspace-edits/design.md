# Workspace edit design

## Context

Decision 8 puts scanning inside the format plugin. Decision 12 gives Ardent ownership of approval, source writes and
sync. The hosted agent already stages a source file and its tag view, and resolves a step result to the resulting node
path. Today each prepared step carries one source buffer. At execution the host prepares it again and compares the
candidate digest. A provider that resolves references across files can give a different answer on a second request.

## Goals / Non-Goals

Keep one review path for the outline and hosted agent. Preserve the existing command spellings, structural checks,
initialization prompts and single-file limits. TASK-41 owns language-server startup, position conversion and the live
Rust rename provider. TASK-33 owns general commands.

## Decisions

### Share action descriptions and retain the prepared answer

Use `ardent-core` for the action ID, argument and result descriptions, and values shared by callers. Resolve plugin
action IDs through the existing declarations and effective grants. The test provider declares `rust.rename` with a
required string `new-name`. Display titles carry no authority. The addressable result for create is the created child,
for set the edited node, and for rename the renamed declaration.

Put project-level provider dispatch in `ardent-cli`. The provider describes its actions, discovers offers for a target
and prepares one offer against host-supplied snapshot contents. Keep the existing component calls and structural
validation in the create and set adapters, with `ardent-format` retaining the component boundary. Preserve outstanding
initialization and authored tag-view effects. The test provider uses the same dispatch as the future language-server
adapter. It must see the projected input and can return a prepared two-file answer without launching a process.

Keep one host-owned prepared result per step. Record its input revisions, replacements (file, byte range, expected bytes
and new bytes), resulting node path, expected revisions after publication, and any existing view effects. Validate
original ranges against the same snapshot, reject overlap or ambiguous ordering, and preserve bytes between edits. Keep
the reviewed replacements through approval. A digest can identify an edit but cannot reconstruct the bytes a reader
approved.

### Distinguish files eligible for a write from inputs used for resolution

Use the project file rules in `ardent-cli/src/tracked/project_files.rs` to determine source scope independently of
format matching. Require a regular file inside the open project and enforce exclusions, Git ignore rules and the
nested-project boundary. Protect Git metadata and `.ardent/` from plugin-supplied source replacements. Check paths again
when opening files for publication. A structural edit retains its original, narrower grant. A rename also requires a
grant on the selected declaration and a provider result tied to that declaration.

For rename, the resolver identifies the declaration and its references on the supplied snapshot. The host checks the
provider's proposed ranges and replacement text against that independently resolved set before presenting the edit.

Let the host identify the snapshot used for resolution. Account for file contents, membership and other inputs such as
configuration that could change the answer. A conservative first implementation can compare a manifest of relevant paths
and content revisions plus a revision for resolver settings. Compare it again on approval, including added, removed and
renamed files. A write-path-only check misses new callers. If the provider cannot establish which snapshot it used,
decline preparation. Create and set retain their existing source and view revision checks.

### Project and review steps in order

Extend the staging in `ardent-cli/src/agent/plan.rs` across every affected file. Overlay a step's validated edits and
view changes on the previous snapshot, then rescan affected outlines and bind its result. Supply that state to the next
provider. Bind later locations to the step's input bytes so earlier insertions cannot shift the displayed range. Refuse
a dependent preview if its provider can only read the on-disk project.

Pass review data to `ardent-tui` for both callers. Show each replacement's old and new text under its file and innermost
enclosing node. Use one-based line locations when an outline or node is absent and distinguish multiple replacements on
one line. Keep whole-plan approval for the hosted agent.

### Publish and recover one action at a time

Before the first write, check the plan's observed base inputs and grants against the current project, accounting for
grants or nodes that only exist in the projection. At each step verify its inputs against disk plus the expected effects
of completed steps. An external change between steps can stop the rest of the plan. Recheck the whole action before
publishing its first file.

Under the project lock, save the approved edit in `.ardent/.pending-workspace-edit.yaml` before writing any source file.
Keep the approved replacements, the original and expected file contents, and the inputs needed to recheck permission and
reference resolution. Bind the record to the approval and project using private per-user verification data. A later sync
must verify the record before it can finish pending writes. Replace each file as a unit and classify all its
replacements together. Before each replacement check for intervening edits. On recovery, account for already-published
files when checking resolution inputs. Finish remaining reviewed writes only if the expected state and permissions still
hold. Preserve conflicting files and report them for reconciliation. Retry a failed sync independently of publication.

## Risks / Trade-offs

- A conservative resolution manifest can require fresh review after an unrelated edit. Narrow its scope only when the
  provider can account for everything that affects resolution.
- External editors can observe intermediate files during a multi-file action. Report which writes reached disk and
  exercise recovery after each publication boundary.

## Migration Plan

Adapt create and set behind their current entry points first. Use a deterministic provider to test the workspace
contract before TASK-41 integrates it. Retain recovery support for existing interrupted structural actions. Fresh
projects acquire the workspace recovery record only when they publish an approved workspace edit.
