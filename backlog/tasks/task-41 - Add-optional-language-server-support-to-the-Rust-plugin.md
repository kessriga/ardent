---
id: TASK-41
title: Add optional language server support to the Rust plugin
status: Done
assignee:
  - '@codex'
created_date: '2026-12-04 15:38'
updated_date: '2026-12-11 18:19'
labels: []
milestone: m-4
dependencies:
  - TASK-39
references:
  - TASK-36
  - TASK-33
  - decision-12
  - >-
    https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#textDocument_rename
  - >-
    https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#textDocument_codeAction
  - openspec/changes/archive/2026-12-11-task-41-rust-lsp
type: feature
ordinal: 41000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A reader who renames a Rust method from the outline expects calls to that method to follow, even in another file. Two
types can define methods with the same spelling. Let the existing Rust format plugin package declare optional Language
Server Protocol (LSP) support so the language server can resolve the selected symbol. Ardent manages the connection and
source writes. The package supplies the Rust-specific settings. Rust uses rust-analyzer by default. Users can disable it
or choose a compatible executable in User Settings. Project Settings cannot select an executable.

A command may invoke one semantic action or compose it with other actions. Use semantic rename as the first action with
a stable identifier and typed arguments. The selected declaration’s rename grant covers the approved edits to its
resolved references in files that Ardent’s project write policy permits. Other refactorings depend on the language and
selection. TASK-33 covers general command execution. For now, bind `r` in the source outline to semantic rename. TASK-39
owns workspace edit preview, approval and recovery.

Define shared LSP commands, their properties and the tags they need in the `lsp` namespace. Each plugin’s command
inherits the corresponding LSP declaration. Press `C` in the explorer or outline to browse the read-only Commands
outline. Like Settings, it groups entries by plugin and lets the reader inspect their properties.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The Rust package declares rust-analyzer as its default and accepts a compatible server override.
- [x] #2 Rust outlines and structural actions work when LSP is disabled or the server is unavailable.
- [x] #3 The host negotiates server capabilities. The scanner keeps its sandbox. Core has no Rust refactoring catalog.
- [x] #4 The outline and agent can request rename on the selected identifier with the same grant and typed arguments.
- [x] #5 A two-file rename updates resolved calls and preserves calls to another method with the same name.

- [x] #6 A stale or unauthorized edit rejects the whole rename. The host applies the approved preview and syncs.
- [x] #7 Interactive discovery lists the refactorings the server offers for the selected range.
- [x] #8 Grants and saved commands use stable action IDs and argument contracts. Display titles confer no permission.
- [x] #9 One grant on the declaration covers reviewed edits to resolved callers in writable project files.
- [x] #10 Plugin LSP commands inherit their properties and tags from command declarations in the `lsp` namespace.
- [x] #11 Rust rename has a stable ID and inherits its identifier target and required new-name argument.
- [x] #12 From the explorer or outline, `C` opens Commands grouped by plugin. Esc restores the original selection.
- [x] #13 On Rust → Rename, `p` shows resolved properties, inherited tags and their declaring owners.
- [x] #14 The Commands outline lists declared LSP commands offline and explains why they are unavailable.
- [x] #15 Only User Settings can override the default server executable. A project cannot enable a server on its own.
- [x] #16 If the project write policy excludes any proposed edit, Ardent names the path and rejects the whole rename.
- [x] #17 The `C` catalog supports inspection only. Browsing or selecting a command never runs it.
- [x] #18 On an eligible source outline node, `r` asks for the new name and opens the rename preview for approval.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 README and specs match the new behavior
- [x] #2 OpenSpec change archived in the same PR when the task has one
- [x] #3 Record the maintainer’s passing just check after the last code fix. For planning alone, run the docs checks.
- [x] #4 Changed Markdown is formatted with rumdl.
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Use the OpenSpec change for the implementation sequence. After TASK-39 supplies reviewed workspace edits, add command
declarations and user opt-in, connect the language server, route rename through shared review, then add the browser
controls and verify the two-file rename.

Address the eight review findings. Track semantic inputs independently of writable files and check them at approval,
resolve trait declarations before granting edits across implementations, use package-owned command identities and
transitive eligibility, and test session startup, cancellation and user opt-out. Re-run the fast gate with the live Rust
browser fixtures.

Recheck the original semantic scope when resuming an interrupted rename. Test shared scanner namespaces through package
loading and expose the offline reason in the inspector. Honor server sync capabilities and user opt-out during requests,
cache range conversion per document, and verify all seven review fixes with the fast gate.

Enable the bundled Rust language server on demand with no User Settings entry. Keep an explicit off switch and
executable override, update the specification and README, and exercise the default and opt-out through the terminal
browser.

Open the rename prompt immediately, grant semantic rename to named Rust declarations, register the live examples as
Cargo targets, and verify observe2 from both project roots. Extend reviewed workspace edits to include LSP-proposed
module file and directory moves. Validate the symbol and both paths, present moves alongside edits, and checkpoint their
publication for recovery.

Start configured language servers when the interactive project browser loads its format plugins. Reuse in-flight
initialization for the first preview, stop retired servers, and verify startup, opt-out, noninteractive commands, and
fresh approval checks.

Time the rust/gauge.rs module rename from Enter to the approval prompt, remove measured redundant preparation while
preserving fresh reference and write checks, and turn replacement groups into labeled, selectable, foldable review rows.
Verify selection, folding, stale sibling references, and the same before/after timing scenario.

Extend the gauge example with Rust modules in separate files. Exercise the same method rename from the examples project
and the enclosing workspace, inspect folded file and target rows, and verify every reviewed source after approval.

Check parameter bindings on the proposed Rust source, handle macro and raw-identifier references, verify ignored callers
before offering approval, and round-trip YAML-like identifier spellings. Make captured-source restoration durable before
retiring approval, preserve completed move statuses and show withdrawal guidance on recovery conflicts. Exercise each
review case, then run the combined fast gate and strict spec validation.

Remove the Commands-only inspector heading. Use the existing type hierarchy for concrete commands and their shared LSP
declarations, show grant owners on the standard action property, and verify inherited arguments, parent restrictions,
offline browsing and cache refresh.

Show fully qualified command IDs in the Commands outline. Render the action marker through inheritance in declaration
catalogs and inspectors. Move new-name into the ordered argument contract, verify its metadata and runtime use, and
check offline browsing.

Reproduce the hosted planner startup conflict with the installed Codex app-server, accept its documented local-session
permission, and verify that conflicting managed settings still stop planning.

Keep long reasons on one selectable review row, verify the full text opens with v, and mark action IDs throughout agent
plan review.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Rebased on the merged TASK-39. The terminal test with rust-analyzer 1.96.0 canceled a preview, changed the caller file
externally and approved a fresh two-file rename. Only Engine::reset and its resolved call changed. Separate browser
tests inspected inherited plugin properties offline and verified that only the User Settings executable starts.

The real-server test also excluded calls.rs, then changed it between preview and approval. Ardent identified the
affected path and preserved both files on each rejection. Protocol tests cover range-specific read-only discovery,
negotiated character encoding, document versions and unsupported file operations. Native guest tests and both Wasmtime
packaging tests passed.

The final just check-fast passed after the cancellation and Tags navigation fixes. Strict OpenSpec validation passed all
17 items. The full just check and OpenSpec archive are pending finalization.

Review fixes verified in the terminal with rust-analyzer 1.96.0. Renaming a trait implementation covered the trait, both
implementations, and concrete and dynamic callers. A caller added in an excluded file or a sibling Cargo package
invalidated approval before the first write. The first preview started one server and succeeded with an unrelated
malformed Rust file. Removing user opt-in stopped the idle server.

The final just check-fast passed, including all 19 browser tests. Tests covered distinct command IDs for plugins sharing
a scanner namespace, inherited grants, and cancellation of a blocked didOpen write. Native guest tests and both package
tests also passed.

Second review fixes passed just check-fast, including all 20 browser tests. With two approved files already published, a
live rust-analyzer session detected a new sibling-package caller and preserved the pending edit. Recovery completed
after the new caller was removed. Opt-out interrupted both startup and an active request. Protocol tests checked
document synchronization capabilities, disabled code actions, and one source read per referenced file per reply. Rust
and Markdown shared a scanner namespace with separate command catalogs and file-root grants. The full just check remains
pending finalization.

Rust now uses the bundled rust-analyzer default on demand. The live browser tests renamed methods across files with no
User Settings file and with a settings file that omits Rust. They also verified executable overrides and stopping an
idle or busy server with enabled: false. The final just check-fast passed. An earlier run reported a transient project
lock in a workspace reference test. The complete rerun passed without changes. Strict OpenSpec validation passed all 17
items.

The rename shortcut now opens the name prompt locally. The Rust package grants rename on 14 named declaration kinds.
Registering the example sources as Cargo targets makes rust-analyzer resolve the observe trait method, its
implementation, and both test calls. Module renames carry each reviewed source and destination with their text edits.
Approval records the original object and parent, binds the directory inventory, and checks for collisions. Sync can
resume between module moves. Withdrawal can return a captured source after cache or project receipt loss.

Final just check-fast passed on macOS, including all 21 browser tests and the live rust-analyzer module recovery and
shorthand tests. A separate overlapping run timed out in three browser previews. The final gate ran alone and passed
without changing the assertions. Strict OpenSpec validation passed all 17 items. The maintainer’s full just check and
archive remain pending.

The interactive project browser starts enabled language servers after verifying the format plugins and before scanning
source files. A PTY test held initialization open through navigation and typing a rename, then confirmed that the same
PID returned its first preview. Quitting during initialization reaped the server. User opt-out, live settings changes,
and ordinary one-shot commands passed. A live rust-analyzer test verified that a sibling caller added after startup was
detected before preview and again before publication. The final just check-fast passed on macOS, including all 23
browser tests. Strict OpenSpec validation passed all 17 items; the maintainer’s full just check remains pending.

Measured Enter to approval while renaming mod gauge to gauge1 in a copy of the bundled examples inside the full Cargo
workspace. With the background server ready, the median of three terminal runs fell from 7.073 s to 3.545 s (candidate
range 3.504–6.049 s). With immediate input, one run fell from 14.846 s to 4.546 s. Fresh rust-analyzer sessions compute
queries on demand. The sibling-crate test still rejected a new external caller before preview and again before
publication.

All four candidate runs showed selectable file, target, range, old and new rows. Folding mod gauge hid 3:9 while mod
tests still showed its replacement at 49:16. Canceling preserved the original source. The final just check-fast passed,
including 23 browser tests. Strict OpenSpec validation passed all 17 items. The full just check remains pending for the
maintainer.

Files and targets start folded in both rename review windows. The bundled gauge example now has callers in
station_report.rs and tide_alert.rs. A live rust-analyzer browser test ran from both the examples project and its
enclosing workspace, checked the three folded files before approval, and verified all six renamed occurrences afterward.
The final just check-fast passed with four test threads. An earlier run reported a transient project lock in an
agent-plan test, which passed in the final run. All 17 OpenSpec items passed strict validation.

Fixed all seven review findings. Live rust-analyzer tests reject parameter shadowing and omitted local macro captures
before approval, apply safe renames to n and raw identifiers, and preserve formatting placeholders. The browser reports
a newly added caller in a Git-ignored Rust module on the first preview. Approval receipts preserve YAML-like strings.
After an interrupted module move, recovery flushes both directories, reports verified progress, and explains how to
withdraw approval. The final just check-fast passed, including all 24 selected browser tests and the live multi-file
rename. The full guest workspace test suite passed, the bundled Rust component matched the rebuild, and all 17 OpenSpec
items passed strict validation. The maintainer’s full just check remains pending.

Removed the Commands-only heading from the property inspector. A package command now has its shared LSP command as its
type, and the shared command has type system.action. The standard action properties show the package grant owners and
ordered arguments. The required new-name argument and optional parent-types restriction retain their runtime roles.
Existing package manifests and declaration caches are covered by a sync regression test. The final just check-fast
passed, including the offline inspector, cross-file rename and cache transition. All 17 OpenSpec items passed strict
validation.

Commands now lists @rust.rename by qualified action ID. Action markers follow transitive inheritance in catalog rows,
type navigation, typed references and tag choices. Rename defines new-name once as a required string in its argument
list. The inspector and hosted-agent signature use that declaration. The final just check-fast passed, including all 24
selected browser tests, live module rename through an agent plan, and picker and inspector regressions. All 17 OpenSpec
items passed strict validation.

Codex 0.175.0 reports allowLocal=true by default. Ardent now accepts this local-session permission at startup and after
sign-in. Conflicting managed settings still stop planning and the diagnostic names the setting. A terminal smoke test
entered “rename mod gauge to gauge1” and reached turn/start with the installed app-server, a simulated signed-in account
and no model call.

Agent plan headings and action rows mark action IDs with @. A long single-line reason now ends in an ellipsis at the row
boundary. The terminal review test checks that v opens its full text and Esc restores the selected row.

The shared long-text viewer leaves one terminal cell of padding on each side. Text and key hints use the same inset, and
scrolling uses the padded width.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The Rust format plugin exposes @rust.rename to the outline and agent. Readers can inspect commands offline and approve
edits to declarations and callers, including module file moves. Rust starts rust-analyzer by default and respects User
Settings overrides. The delegated just check passed on macOS, including formatting, Clippy, workspace tests, build and
all 11 recipe tests. The two-file browser test ran with rust-analyzer 1.96.0 and verified that renaming a method updates
its resolved callers and preserves a same-named method. All 182 native guest tests and both packaging tests passed.
<!-- SECTION:FINAL_SUMMARY:END -->
