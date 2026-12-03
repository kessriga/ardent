---
id: TASK-36
title: Host an agent in Ardent with project reads and permitted source actions
status: Done
assignee:
  - '@codex'
created_date: '2026-12-02 17:01'
updated_date: '2026-12-03 15:24'
labels: []
milestone: m-4
dependencies: []
references:
  - decision-12
  - TASK-31
  - TASK-30
  - TASK-33
  - openspec/changes/archive/2026-12-02-task-36-host-agent
  - openspec/changes/archive/2026-12-03-task-36-explain-source-actions
  - TASK-39
  - openspec/changes/archive/2026-12-03-task-36-outline-action-browser
  - openspec/changes/archive/2026-12-03-task-36-action-window-title
  - openspec/changes/archive/2026-12-03-task-36-inline-property-arrows
  - openspec/changes/archive/2026-12-03-task-36-property-key-guide
  - openspec/changes/archive/2026-12-03-task-36-dialog-shortcuts
  - openspec/changes/archive/2026-12-03-task-36-pane-property-controls
  - openspec/changes/archive/2026-12-03-task-36-toggle-key-hints
type: feature
ordinal: 36000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A user needs to start an agent in the open project and let it work on the same outline. Use the existing Rust function
creation action to exercise a real hosted session. Ardent owns the project tools and checks every requested source
write. The session must work even when local command execution is unavailable.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A user can start an agent in Ardent, read project source and address outline nodes by node path.
- [x] #2 Read-only discovery shows the same granted, plugin-supported actions to the outline and agent.
- [x] #3 Signatures give the verb, ordered parameter names and types, required arguments and value constraints.
- [x] #4 Both callers can create rust.fn reset in an eligible impl and receive the new node path after sync.
- [x] #5 Direct requests recheck grants, format ownership, revisions and arguments. Rejection preserves source bytes.
- [x] #6 Ardent owns agent writes. Agent tools cannot modify files or grants directly or run unrestricted commands.
- [x] #7 Local commands and subprocesses, if offered, have writable scratch and OS-enforced read-only project access.
- [x] #8 The restriction covers alternate paths, open handles, Git metadata, tags, configuration, source and plugins.
- [x] #9 Without enforceable isolation, local commands are disabled and the agent can still request permitted actions.
- [x] #10 A ChatGPT sign-in starts a Codex session with the selected outline node path and revision.
- [x] #11 Only Yes in the plan modal authorizes the displayed steps. No or Esc leaves source unchanged.
- [x] #12 Both callers can set visibility and return type using the default Rust grants.
- [x] #13 Create and set each sync independently, producing fn reset() -> u32 {} with its body empty.
- [x] #14 Planning can find and read complete project source files, including files with no outline.
- [x] #15 Tags explain grants. The outline shows editable inline properties and offers a foldable action list on a.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Record the passing full just check run authorized by the maintainer after the last fix when the AGENTS.md
      verification gate requires Cargo. For prose or planning changes only, the documentation checks passed.
- [x] #2 Changed Markdown is formatted with rumdl
- [x] #3 README and specs match the new behavior
- [x] #4 OpenSpec change archived in the same PR when the task has one
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Establish the project-bound Codex session with ChatGPT sign-in and verify tool restrictions.
2. Share action discovery and checked property edits, including the two default Rust grants.
3. Display and enforce the approved plan, resolving dependent targets after each sync.
4. Exercise the two-step example and failure cases from the outline and hosted session. See the linked OpenSpec tasks
   for verification.

5. Fix the reviewed approval, read, clarification, property and cancellation paths. Cover the reported cases, rebuild
   the Rust package and rerun the full gate.

Address the second review. Recheck ignore rules and source snapshots during hosted reads, cancel discovery promptly,
bind approved actions to their source and format, expose CLI revisions, support set grants in project tags, and preserve
compact Rust signatures. Rebuild the guest and verify the full gate.

Explain declared and inherited actions in the tag inspector, expose live signatures for the selected node, document both
views, and verify them on rust.fn. Track prepared multi-file edits and dependent previews separately.

Keep folded lists on one row, mark nodes with inline-editable properties and move source action discovery to a navigable
outline dialog. Update key bindings, tests and documentation.

Move the shared target to the action window title, halve its width and close only that window with q. Check normal,
narrow, empty and loading states.

Reflect the per-node inline list state in the editable property marker. Test opening and closing the same list and
leaving read-only nodes unmarked.

Use paired triangles for editable inline properties. Display navigation keys in property windows and editing controls
during value entry, using the configured bindings. Verify the controls and a sample for testing the hosted agent.

Widen the action window, share compact keymap-driven list controls, and move Ask agent to g. Show the plan as bullets
and handle q without approving or interrupting a write.

Render keymap-aware hints on the focused Outline or Source border and exercise focus changes, personal bindings and
narrow panes.

Expose property and resize controls in the focused reading panes, render hints inside their content area, and put the
selected node and inspection context at the top of the property window. Check personal bindings, source paging and
narrow layouts.

Hide navigation hints at launch, toggle them during navigation with the question-mark binding, and inset every footer
line by a cell. Exercise focus changes, action lists, editor text and the packaged terminal.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The final signed-in sample found api/caller.py and returned the created function and return child paths. With an
external edit between the two actions, Ardent reported one completed step, rejected the second, and preserved the
function and the external edit. Missing and unsupported Codex binaries both produced a diagnostic in the modal.

The final fast gate passed all 219 tests. Strict OpenSpec validation passed. Replacing the default Rust component with
its previous create-only release removed the visibility action and a direct request left the sample source
byte-identical.

The maintainer’s first full run found two Clippy errors. The next exposed a shared pseudo-terminal fixture that used the
launching terminal’s width. Reproduced a 50-column browser rendering at 155 columns. Giving each fixture its own
controlling terminal restored the 50-column output, keyboard input, disconnect and signal handling.

The first terminal-fixture fix exposed a macOS exit stall with unread output. Detaching from the launching terminal
while retaining only the fixture descriptors preserved its width and let the child exit without a final read. Verified
both behaviors with the same nested-terminal reproduction.

The remaining browser timeout came from compiling the embedded computed-property interpreter during the first file open.
The fixture now warms it before timing interaction. Its screen assertions and deadlines are intact.

Verified the review fixes with the packaged Rust plugin, including compact signatures and a return type containing a
local const function. A temporary format plugin confirmed that a derived node can discover and edit an inherited source
property. An 8 MiB request blocked on a local provider cancelled in 421 ms and its process and session directory were
cleaned up. The project reader snapshots each file once per planning turn and uses base64 to preserve non-UTF-8 bytes.

The second review fixed hosted ignore-rule loading and cancellation, source snapshots during concurrent writes,
format-bound action revisions, project set grants, and compact Rust property edits. Scripts can discover a token with
action list --with-revision and supply it to action run --revision.

The tag inspector shows direct and inherited action grants. The node property list uses the same revision-checked
discovery as the hosted agent. A terminal test with the packaged Rust plugin followed rust.fn to its visibility grant,
found the return child in live discovery, and confirmed the source stayed byte-identical. TASK-39 tracks prepared
workspace edits and dependent previews.

Verified the action list with the packaged Rust plugin on a pseudo-terminal. The test opens and folds set declared-type
on /return, closes with Esc and checks unchanged source. Keyboard regression tests also exercise both page keys after
resizing a long action or an empty result.

Verified the half-width title and q dismissal with the packaged Rust terminal test. TestBackend coverage checks
centering, truncation of long paths, first-row navigation and dismissal with a pending agent request.

Verified custom property movement and edit hints, the save/cancel footer on drafts, and the back/close keys in the
packaged Rust tag inspector. For the hosted agent smoke test, a disposable sample with an empty inherent impl offers
create rust.fn under the installed Codex CLI 0.173.0.

The action and property lists use the same configured navigation keys. In Ask agent, q is always text in request and
clarification fields. Esc closes those fields. During review q dismisses the plan, and during an approved write q
returns to the outline while work continues.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The signed-in agent used the selected impl and a Python caller to propose creating reset with return type u32. Source
stayed unchanged in the review modal. Acceptance created the function and set its return child, leaving its body empty.
Earlier live checks covered declining, clarification and a stale source between approved steps. After the second review,
the maintainer-authorized full just check passed formatting, Clippy, all 529 Rust tests, the workspace build and 11
recipe tests on macOS. All 32 browser tests, 222 fast tests, 96 native guest tests, 2 packaging tests and 14 strict
OpenSpec validations passed. The bundled Rust component matched the freshly staged package.

The property inspector now explains the set visibility grant on rust.fn. Live discovery from the selected function lists
its return child and argument constraints. The packaged terminal test verified both views and preserved the source byte
for byte. After this addition, the maintainer-authorized just check passed formatting, Clippy, 530 Rust tests (including
33 browser tests), the workspace build and 11 recipe tests on macOS. The fast gate passed 222 tests, and all 14 active
OpenSpec specs passed strict validation. TASK-39 covers prepared workspace edits and dependent previews.

The outline now opens available actions with a and child creation with o. Foldable action rows use relative child paths
and show their arguments on demand. A gray ⇩ marks nodes with writable inline properties. List summaries occupy one row
and the tag inspector shows granted-by. The final maintainer-authorized just check passed formatting, Clippy, all 535
Rust tests (including 33 browser tests), the workspace build and 11 recipe tests. All 227 fast tests and 14 active
OpenSpec specs passed.

The action list now occupies half its former width. Its title identifies the selected node, focus starts on the first
action and q returns to the same outline node. The final maintainer-authorized just check passed formatting, Clippy, 536
Rust tests, the workspace build and 11 recipe tests. The 228 fast tests and 14 active OpenSpec specs also passed.

Editable inline properties now show ⇩ when closed and ⇧ when open. The render test follows both Tab transitions on a
clipped node label and checks that read-only properties show neither arrow. Discovery with the packaged Rust plugin on
the gauge example confirmed that the trait method observe offers the return type edit and a free function offers both
visibility and return type. The final maintainer-authorized just check passed formatting, Clippy, 536 Rust tests, the
workspace build and 11 recipe tests. All 228 fast tests and 14 active OpenSpec specs passed.

Editable inline properties now use ▼ when closed and ▲ when open. Property windows show the configured navigation keys
above the breadcrumb, offer edit for writable rows and show the active editor’s controls during value entry. The final
maintainer-authorized just check passed formatting, Clippy, 536 Rust tests (including 33 browser tests), the workspace
build and 11 recipe tests. All 228 fast tests and 14 active OpenSpec specs passed.

The focused Outline and Source panes show shortcuts from the active keymap on their bottom borders. The action list is
1.5 times its former width and shares compact movement and folding hints with the property editor. Ask agent opens with
g, displays plan steps as bullets in execution order, and accepts q as text during request and clarification entry.
Terminal and renderer tests exercised focus changes, custom bindings and dismissal. Final just check-fast passed 230
tests. The authorized just check passed formatting, Clippy, 538 Rust tests including all 33 browser tests, the workspace
build and 11 recipe tests. All 14 active OpenSpec specs passed strict validation.

Source and Outline now show Tab properties, p property list and m resize using their configured keys. The focused pane
lays out its hints inside the content area. The property list title names the node, nested inspections show their path
beneath the title, and closing a list opened from Source restores Source. The terminal and renderer tests passed,
including draft preservation and remapped controls. The final just check-fast passed 231 tests. The full just check
passed formatting, Clippy, all 539 Rust tests, the workspace build and 11 recipe tests. All 14 active OpenSpec specs
passed strict validation.

Shortcut hints start hidden and share one setting across Outline, Source, the property viewer and the action list. The
navigation toggle defaults to ? and accepts personal key bindings. Visible hints have a one-cell left inset. The
packaged terminal test exercised showing and hiding hints across all four views. Renderer tests verified remapping,
formula text entry and padding. The final just check-fast passed 231 tests. The full just check passed formatting,
Clippy, 539 Rust tests including all 33 browser tests, the workspace build and 11 recipe tests. All 14 active OpenSpec
specs passed strict validation.
<!-- SECTION:FINAL_SUMMARY:END -->
