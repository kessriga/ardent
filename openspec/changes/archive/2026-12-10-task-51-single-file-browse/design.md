# Design

## Context

The project browser in `ardent-cli/src/browse.rs` finds a project, starts sync, reads a cached structure and combines
format properties with stored view entries. Its save callback expects a project. TASK-50's Settings prototype scans YAML
after regrouping it by provider. A range in that display copy can identify different bytes in the file on disk.

## Goals / Non-Goals

Both entry points need one document with a real source path, its matching bytes, and source edit targets. TASK-50 can
group rows by provider while retaining a reference to each real source node. YAML packaging, Settings navigation and
scope-specific validators belong to TASK-50. Project sync, stored views, the agent and project-wide structural actions
stay in the project browser.

## Decisions

### Resolve the format at the entry point

In `ardent-cli`, dispatch the optional browse path before project discovery. Reuse user package discovery and the
manifest pattern matcher in `ardent-format`. Use the source file's parent as the matching root so relative and absolute
spellings of the same path select the same package. Require exactly one match, following the ambiguity diagnostic used
for tracked files. A calling view can pass a verified, known format directly. This lets Settings use YAML even when the
project does not track it.

### Build the document from one source snapshot

Keep file I/O and the single-file session in `ardent-cli`. Read the regular file under the existing source size limit.
Scan those bytes through the validated component interface (decision-8), build the outline with `ardent-core`, then use
the same bytes and outline to obtain format details, inherited properties and permitted edits. Keep the structure in
memory. A temporary Ardent project would bring its own sync, locks and stored views into an operation on one file.

In `ardent-tui`, reuse the document, outline navigation, preview and property editor. The CLI starts the browser on the
open document. An existing view opens the same document within its event loop. Bind save and reload to that document's
file and format. Keep the host file path separate from row labels and displayed node paths. A provider heading may group
rows, but it cannot supply source coordinates.

### Resolve the action once per node

After discovering the edits supported on the node, resolve its declared primary action against the actual offers. The
inspector, outline edit binding and hint use that result. On the TASK-51 base, the property edit and node content edit
take different paths. Preserve supported actions on both paths. TASK-50 already exercises per-node resolution and
unifies content edits on its branch. Reconcile the shared behavior when integrating the branches. TASK-51 can verify it
today with a Rust function and its parameter container.

### Validate before replacing the file

Follow decision-12 for host-owned edits. Share the existing source-action grant checks, candidate rescan and guarded
replacement in `ardent-cli`. Bind the draft to its source revision, file identity, node and format. Give the caller the
complete candidate bytes after structural checks and before publication. A caller with no additional validation uses the
ordinary source checks.

Recheck the active draft and target at publication, using the existing filesystem protections. A rejected or stale edit
leaves the current file intact. After success, rebuild the document from the written file and select the resulting node.
A refresh error after publication must report that the write succeeded so a retry only reloads the document.

Keep the file displaced by replacement until its identity and contents have been checked. Restore a conflicting version
if the candidate is still at the destination. If another save intervenes during recovery, keep the displaced version and
report its location.

## Risks / Trade-offs

- A project-installed plugin may give a different outline. The explicit command consistently uses the user installation.
  Document this difference beside the CLI example.
- Project and standalone editors can open the same path. Test a stale draft against an external write and retain the
  existing checks for file replacement, permissions and links.
- A Settings row can move when grouped. An embedded-view test should open the actual file, edit a source node and
  inspect the bytes on disk independently of the displayed row.
