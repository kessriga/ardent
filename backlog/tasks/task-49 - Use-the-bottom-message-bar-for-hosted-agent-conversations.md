---
id: TASK-49
title: Ask the hosted agent from the outline and continue in a modal
status: Done
assignee:
  - '@codex'
created_date: '2026-12-09 00:22'
updated_date: '2026-12-09 14:16'
labels: []
dependencies: []
references:
  - TASK-36
  - openspec/specs/hosted-agent/spec.md
  - openspec/specs/outline-browser/spec.md
  - openspec/changes/archive/2026-12-09-task-49-agent-conversations
type: feature
ordinal: 49000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A short question fits in the bottom message bar. Long replies need a scrollable window where readers can see who said
what and which node they meant. Keep one conversation for the open project until the browser closes. Command parsing and
saved transcripts are outside this task.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 In the outline, `:` focuses the bottom bar in insert mode. Printable shortcuts enter text.
- [x] #2 Enter sends a nonblank draft for the selected node once and opens the modal. Esc cancels the draft.
- [x] #3 Diagnostics stay readable and preserve the draft and cursor. Blank input sends nothing.
- [x] #4 The default `G` opens or resumes Ask agent. Key hints show the binding. Lowercase `g` is free by default.
- [x] #5 The modal label reads `Ask agent: notes.md#list.1` for that target. Its own input accepts a literal colon.
- [x] #6 One scrollable transcript labels You and Agent turns, wraps replies and lasts until the browser closes.
- [x] #7 Modal follow-ups keep the target. A bar question on another node labels the change and keeps earlier turns.
- [x] #8 Esc closes the modal. A reply signals readiness. Reopening restores the exchange and reading position.
- [x] #9 The agent can answer in plain text and use prior turns. Only explicit plan approval permits an edit.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 The final summary records the maintainer's passing manual run of the full suite (just check) after the last fix
      when the AGENTS.md verification gate requires Cargo. For prose or planning changes only, the documentation checks
      passed.
- [x] #2 Changed Markdown is formatted with rumdl
- [x] #3 README and specs match the new behavior
- [x] #4 OpenSpec change archived in the same PR when the task has one
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Extend hosted replies and carry prior turns with their targets. Keep the transcript and modal input in the browser. Add
outline entry and verify both paths against the scenarios and checklist in the linked OpenSpec change.

Fix pending-draft focus, clarification cancellation, outcome dismissal and unbound reopen hints. Preserve personal
shortcuts and cache wrapped history across keystrokes. Cover the six review findings with tests and repeat the terminal
timing check.

Replace release-number checks with app-server compatibility checks and verify startup against the installed Codex CLI.

Let the hosted agent draft a Rust implementation from the requested behavior and verify that the host reviews and
executes the full function plan.

Render the validated steps as a keyboard-navigable outline in plan review. Verify factorial labels, code folding,
paging, and whole-plan approval.

Show argument values as outline entries, fold multiline arguments independently, and keep internal creation scope tokens
out of the review.

Keep a creation argument and its initialization fields together in a selectable fold. Check the parameter example and
nested multiline fields.

Render the plan cursor with the same list control as the outline and Actions modal. Verify fixed gutter alignment,
nested selection, and paging through code.

Start plan review folded, show Target and Action before arguments, and share the multiline editor window with a
scrollable, read-only value viewer. Bind view_text to v for plan values and properties.

Mark target, action and result references with the property circle. Show referenced steps in order. Rename the public
source action to set-content while accepting older commands and restrictions. Verify compact content rows and read-only
viewing.

Supply the source text between the braces as system.node.content on written Rust body nodes. Check inline, multiline,
empty and bodyless cases and rebuild the Rust plugin.

Remove the shared leading indentation when opening text with v. Preserve nesting, blank lines, source values and plan
approval text. Verify a nested Rust body in the terminal.

Keep format-supplied content and use the Source passage when a node has no separate value. Verify the crests parameter
declaration, a whole file, a list and a checkbox. Expose source-range as zero-based byte offsets and open its exact text
with v, preserving original indentation.

Require a reader-facing reason for each step, format bare Rust bodies before preview, and address the five review
findings covering approval keys, wrapped selections, tag targets, computed property inputs, and viewer paging.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The packaged browser passed a terminal smoke test with a deterministic Codex app-server fixture. It sent a question
through the message bar, used prior turns in a modal follow-up, switched targets, kept both exchanges and reopened with
G. The maintainer will run the final just check.

The final just check-fast passed all 527 tests. Strict OpenSpec validation passed all 16 items. The final
packaged-browser smoke repeated the full conversation flow successfully.

Fixed all six review findings. The terminal checks covered a parked draft, clarification cancellation, a personal colon
shortcut and reopening with the modal key unbound. Ten characters after a 650-line reply appeared in 0.23 seconds, down
from 1.51 seconds in the same debug-terminal scenario. The final just check-fast passed 530 tests. Strict OpenSpec
validation passed all 16 items.

Removed both exact Codex version checks. Verified startup and read-only thread creation through the installed 0.174.0
app-server with sign-in and model replies supplied by a fixture. A fixture reporting version 99.0.0 completed the
conversation flow. A server reporting shell access was rejected before the project prompt was sent.

The hosted planner now drafts a signature and body for implementation requests. A packaged-browser test exposed a
watcher sync interrupting approved steps, so execution now waits for the project lock and rechecks the approved
revision. With a scripted factorial plan, rejection preserved the source and approval produced a function that compiled
and passed checks for 0!, 5!, 20! and overflow at 21!.

The agent modal now shows each validated edit as a foldable step. In a packaged terminal with a scripted agent, the
factorial plan showed four named steps, exposed the return type dependency, and folded and unfolded the proposed code.
Rejection preserved the source. Approval produced a Rust function that compiled and passed checks for 0!, 5!, 20! and
overflow at 21!. The final just check-fast passed 536 tests, and strict OpenSpec validation passed all 16 items. The
full gate remains with the maintainer.

Plan review uses the outline property marker for scalar fields and shows each multiline argument as a separate fold. The
factorial browser check verified the parameter fields, the hidden scope token, independent argument folding and the code
alignment. Rejection preserved the file, and the approved function compiled and passed the factorial checks. The final
just check-fast passed 537 tests, and all 16 OpenSpec items passed strict validation.

Creation arguments now own their initialization fields in the plan outline. In the packaged terminal, the rust.parameter
row independently revealed and hid its name and declared type while the target and action stayed visible. The final just
check-fast passed 537 tests, and all 16 OpenSpec items passed strict validation.

The agent plan uses the shared list renderer for its selection cursor. A packaged-terminal check confirmed the standard
left-margin marker and bold highlight on a nested argument, along with folding, code alignment and approval. The final
just check-fast passed 537 tests, and all 16 OpenSpec items passed strict validation.

Plans open fully folded and list Target and Action before Argument. The v shortcut opens a scrollable read-only window
for plan bodies and multiline property values. Terminal verification with a scripted factorial plan covered opening and
closing the viewer, ignoring approval keys inside it, rejecting the plan and applying it. A property-viewer test paged
through a read-only value and returned to the same row. Personal bindings remain effective. The final just check-fast
passed 539 tests, and all 16 OpenSpec items passed strict validation.

Plan detail rows now use the property circle. Using lists referenced steps in execution order. The set-content rename
preserves existing CLI spellings and disabled-action restrictions. Written Rust bodies supply their content property.
Verified the single-line row, multiline count, v viewer, chained plan references, and approved factorial implementation
in the packaged browser. All 540 fast checks, 160 guest tests, two packaging tests, and 16 strict OpenSpec items passed.
The maintainer retains the full gate.

The property viewer uses format-supplied content and falls back to the Source passage. Verified the crests parameter,
file and list content, Markdown checkbox text, and original byte ranges in the packaged terminal. The Rust body viewer
removed the shared margin and kept nested indentation. The raw viewer preserved markers, braces and indentation. The
fast gate passed 543 tests and strict OpenSpec validation passed all 16 items. The maintainer retains the full gate.

The view-text key now opens View content for a single line. The terminal check opened Done on a Markdown checkbox,
returned to the selected row with Esc, and confirmed the source file was unchanged.

Plan review now selects every visible detail, argument and initialization field. Verified the lowercase labels and
parent navigation in the packaged terminal with a factorial plan. Dismissing the plan preserved the source.

Each step now carries a reason that the reader can open with v. Packaged terminal checks covered multiline and
single-line reasons, a full project tag target, safe approval with remapped navigation, a cursor on a wrapped row, and a
completed count on a large Markdown file. An approved factorial plan wrote the reviewed expression on an indented line
between the braces. The read-only viewer reuses its wrapped-row index. All 548 tests in just check-fast passed, as did
the guest suite, guest packaging tests and all 16 strict OpenSpec items. The maintainer retains the full gate.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Readers can ask the hosted agent through the outline message bar, continue in a target-labeled modal and inspect each
proposed edit and its reason before approval. Terminal checks covered history, cancellation, remapped keys, multiline
viewing and a factorial implementation. The maintainer delegated the final just check. Formatting, Clippy, all 1,042
workspace tests, the build and all 11 recipe tests passed after correcting the empty Rust body test expectation. All 160
guest tests and both packaging tests also passed. The OpenSpec change is archived. All 15 remaining specs and active
changes passed strict validation.
<!-- SECTION:FINAL_SUMMARY:END -->
