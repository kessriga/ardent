---
id: TASK-36
title: Host an agent in Ardent with project reads and permitted source actions
status: In Progress
assignee:
  - '@codex'
created_date: '2026-12-02 17:01'
updated_date: '2026-12-04 14:43'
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
  - openspec/changes/archive/2026-12-03-task-36-function-return-property
  - openspec/changes/archive/2026-12-03-task-36-unify-property-editing
  - openspec/changes/archive/2026-12-04-task-36-inspect-empty-properties
  - openspec/changes/archive/2026-12-04-task-36-tag-child-defaults
  - openspec/changes/archive/2026-12-04-task-36-child-visibility-titles
  - openspec/changes/archive/2026-12-04-task-36-edit-source-nodes
  - openspec/changes/archive/2026-12-04-task-36-scope-child-properties
  - openspec/changes/archive/2026-12-04-task-36-edit-instance-properties
  - openspec/changes/archive/2026-12-04-task-36-instance-members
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
- [x] #16 The function owns the return-type property, including its default set action. An explicit unit type is visible
      and the outline contains no return child.

- [x] #17 Use the common inline or full property editor for granted source actions, including filling an empty Rust
      function property and retrying a failed sync without replaying the write.
- [x] #18 The inline and show-when-empty settings control property rows independently, including a project override for
      an individual plugin property. Inspections title the subject, omit breadcrumbs and show list entries directly.

- [x] #19 From a tag definition, edit typed defaults for a named child. Apply them to matching instances, preserve
      explicit child values, and distinguish node, tag and property scope in the viewer border.

- [x] #20 Readers use e on a supported source node to invoke its declared edit-action. Agents and readers can edit a
      simple parameter name, its written type and a written function body through the same revision-bound actions.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Record the passing full just check run authorized by the maintainer after the last fix when the AGENTS.md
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

Reserve plan review space and gate approval on the displayed review layout, refresh the selected revision on initial
submission, and match minimized operations and their notices to the requested command. Add regressions covering all
three.

Move the written Rust return type onto rust.fn as return-type. Remove the return child and its grant, update agent
result references and the packaged component, and verify the four remaining signature parts.

Use inline as the property metadata name. Honor show-when-empty on property rows, simplify inspector titles and lists,
and replace the separate source property dialog with revision-checked set actions in the shared property editor.
Validate both editor entry points with the packaged Rust plugin.

Allow a project to override show-when-empty on an individual plugin property from its declaration in the viewer. Keep
plugin ownership, inline setting, source values and grants intact.

Keep every declared property in the full viewer. Apply the empty-value setting to inline display and verify both views
with a packaged Rust function.

Store typed child-defaults on the parent tag. Apply them to matching children unless explicitly overridden. Open child
defaults with p in the tag catalog, distinguish definition borders, and verify persisted edits in the terminal.

Resolve the child catalog’s empty-node Boolean from the declared child type, preserving local overrides and reset. Mark
tags and properties in inspector titles and verify packaged navigation and saving.

Implement the approved node edit actions in this PR. Publish the primary action and its argument editor in format
metadata, wire outline and property editing to live action discovery, verify agent approval and bounded source writes,
then test the bundled Rust plugin and terminal workflow.

Scope the named-child default list to editable members of the declared child type and defaults already configured for
that child. Verify inheritance, clearing, and the Rust property viewer.

Keep node actions in the outline, support editing absent instance property values, and explain Rust method visibility in
its property declaration. Verify all three against the packaged browser.

Show effective properties, children and actions on each concrete node grouped by contribution. Expose root.name on nodes
and declarations and route parameter renaming through set name.

Share action declaration fields between a tag and its instances, with dynamic arguments and enabled state resolved on
the selected node. Give Rust visibility-bearing declarations a common vis-item prototype and contextual source edits.
Expose tag prototype relationships and inset the property editor content. Verify on fn observe and EAST_LADDER, then run
the project gates.

Preserve per-node restrictions across unconfirmed sync, recheck source eligibility for every hosted write, follow
chained action results during plan review, and match inherited edit-contents metadata to its effective declaration.
Cover all four review cases and run the fast gate.

Add a Rust receiver subtype and source-backed receiver-form and binding-mutable properties. Let the outline edit key
target the receiver property. Verify real plugin edits through the reader and agent action paths, including stable node
paths, typed receivers and independent reference mutability.

Rename the property action across CLI, agent plans and the inspector. Preserve existing project grants and disabled
actions. Show Rust function bodies relative to their enclosing indentation in the editor and source pane, and restore
source formatting when saving. Verify nested blocks, literal text and byte-preserving round trips.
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

Moved the Rust return annotation to rust.fn.return-type and removed the return child. The packaged CLI and agent tests
verify both steps targeting the created function. The previous live ChatGPT samples exercised the earlier child-based
representation. The review fixes also cover tiny terminals, changes during composition and independent minimized
operations.

The packaged browser set and replaced Rust visibility and return types through the common property editor. The project
property override test hid only empty rust.fn.visibility rows, retained public values, and restored the empty row from
the tag catalog without changing source.

An empty property remains available in the full viewer after a project hides it inline. The outline indicator and
keyboard editor use the same inline filter.

The packaged Rust terminal test edits the params default from the function tag and reopens the project. Core and browser
tests cover typed project members, explicit child overrides and unrelated parents. Render tests inspect the border color
during navigation and editing.

The property viewer leaves one cell on the right; outline labels omit the inline-property triangles. All 258 fast checks
passed on this revision. The full gate is reserved for task finalization.

Fixed the four review findings. The property viewer keeps inherited contents-edit targets separate. An unconfirmed move
preserves an action restriction across candidate nodes after sync. Hosted writes recheck project eligibility, and plan
review carries a created node through later set results. All 259 fast checks passed; the two new hosted-planner
regression tests belong to the finalization suite.

The property viewer shows contextual actions beneath the expanded type and assigned tags. Root grants the primary set
name action. Named Rust declarations expose a writable range, including trait implementation methods, while fixed
structural children retain their names. Sync stores the original candidate paths for disabled actions until an ambiguous
anchor is confirmed.

A live terminal session changed &self to &mut self with the outline edit key and toggled binding-mutable on a &mut
Vec<u8> parameter in the property viewer. Both edits kept the receiver path and reference type. All 264 fast tests
passed, including the packaged receiver and binding action round trip. The full gate remains pending task finalization.

Property actions now use set-property in the CLI, hosted agent and inspectors. Project grants and disabled-action
entries written with the old spelling remain effective. The Rust body editor and source pane share body-relative text,
with original line endings and multiline literal content preserved. A live terminal verified nested indentation, a
byte-identical no-op save and restored indentation after an edit. All 271 fast tests passed in the task worktree. The
full gate remains pending task finalization.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Ardent hosts a signed-in Codex agent with project reads, outline action discovery and a plan that requires the reader's
approval. Readers and agents share the granted Rust source actions. A reader can add or replace visibility and
return-type directly from either property list. The set action checks the exact grant and source revision and retries
only sync after a committed edit. The function can remain incomplete while its body is empty.

The property viewer names the selected node, declaration or tag in the title, omits breadcrumbs, and lists children,
properties and actions by name. Every declared property appears in the full viewer. The inline and show-when-empty
settings control which rows appear under the outline node. Projects can override the empty-row rule for one format
property without changing the plugin or the source. Existing visible settings are accepted as input.

The final just check-fast passed 253 tests. The authorized just check passed formatting, Clippy, 586 Rust tests
including 39 terminal browser tests, the workspace build and 11 recipe tests. All 100 native guest tests including
doctests, two packaging tests and strict validation of 14 active OpenSpec specs passed. The bundled Rust wasm matched
the freshly staged package byte for byte. TASK-39 tracks prepared workspace edits and dependent previews.

The full gate ran in the task worktree using the committed example configuration. Packaged terminal tests also verified
that a function with a hidden empty inline return type can be edited directly in the full viewer, and that its rust.fn
tag definition lists children and actions.

In the tag catalog, p on a named child opens defaults for that parent tag. The browser applies typed project defaults to
matching children and preserves explicit instance values. The shared editor uses a cyan border for node values, magenta
for tag definitions and their child defaults, and yellow for property declarations. The tag catalog shows the inherited
Boolean for each named Rust function child. Terminal tests observed false on generic-params, set it to true, reopened a
second function and cleared the override back to false. Tag titles use # and property declaration titles use ⁘.

The outline edit key invokes the type’s primary source action. The packaged browser changed a parameter name, updated
its declared type and filled a function body in the outline. The same actions are available to an approved agent plan.
Type edits preserve independent step targets and invalidate references to replaced nested nodes.

Named child property lists show editable defaults from the child's type and bases, plus conditional defaults already
configured for that child. The packaged Rust browser test checked both the expanded child and its dedicated viewer in a
project with an unrelated review property.

The property viewer edits instance values, including a first description on an untagged node and each empty priority on
the tagged observe method. The terminal tests reopened all three fields, inspected the visibility declaration on a trait
method and edited body contents only from the outline. The storage regression verified first-entry creation and rejected
stale, invalid and cancelled edits.

The instance property viewer groups inherited properties, concrete children and actions by source. Action entries expose
a Boolean enabled value. A trait implementation shows set visibility disabled. Readers can disable and re-enable a
supported action on a single node. A packaged terminal test reopened the setting and confirmed the sibling kept its
action. Disabling an action after plan review also stops execution on unchanged source. Nodes and property declarations
inherit root.name. Both parameter rename entry points use the same set action and follow the resulting node path.
<!-- SECTION:FINAL_SUMMARY:END -->
