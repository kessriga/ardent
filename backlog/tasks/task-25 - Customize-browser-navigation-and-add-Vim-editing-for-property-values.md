---
id: TASK-25
title: Customize browser navigation and add Vim editing for property values
status: Done
assignee:
  - '@codex'
created_date: '2026-11-29 20:49'
updated_date: '2026-11-30 08:26'
labels: []
dependencies: []
references:
  - openspec/specs/outline-browser/spec.md
  - README.md
  - openspec/changes/archive/2026-11-30-task-25-browser-keymap
  - openspec/changes/archive/2026-11-30-task-25-tree-navigation
  - openspec/changes/archive/2026-11-30-task-25-pane-labels
type: feature
ordinal: 25000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A Neovim user should be able to follow a node into its source, read the passage, then return to the same node or
unfinished property edit by keyboard. Readers can remap pane focus, outline navigation and source navigation
independently in their user configuration. Property values use one setting with two fixed presets, `standard` and `vim`.

### Default navigation

| Focus | Key | Action |
| --- | --- | --- |
| Outline or Source | Ctrl+h | Focus Explorer. |
| Explorer | Ctrl+l | Restore the last focused right pane. Start with Outline for a newly opened file. |
| Outline | Ctrl+j | Focus Source. |
| Source | Ctrl+k | Focus Outline. |
| Explorer or Outline | `j` / `k` | Select the next / previous visible entry or node, skipping inline properties. |
| Explorer or Outline | `h` / `l` | Fold / unfold the selected branch in place. |
| Outline | Tab | Show or hide the selected node’s inline properties. |
| Outline | `e` | Select the first property row if present. Press again on a writable row to edit its current value. |
| Source | `h` / `l`, `j` / `k` | Move one character left / right or one wrapped display row down / up within the selected node’s passage. |
| Explorer or Outline | Space | Toggle the selected branch in place. On a file or leaf, do nothing. |
| Explorer or Outline | `z` | Collapse all branches, including hidden descendants. Select the nearest visible ancestor if needed. |
| Property rows | `j` / `k` | Select the next / previous property row, including read-only rows. |
| Outline or Source navigation | `m` | Reduce the neighboring pane to one labeled horizontal line. Press again to restore the split. |
| Source | Ctrl+U / Ctrl+D | Move up / down by half the visible height of the source pane. |

Directories start collapsed. Explorer marks the open file in cyan and a separate cursor row in yellow. Folding Explorer
leaves the open document intact. Focusing a minimized pane restores the split. Visiting Explorer preserves the
right-side layout, including below 60 columns.

### Editing a property value

The default `standard` preset keeps direct text entry, Enter to submit and Esc to discard. The `vim` preset opens in
Normal mode. Enter submits from either mode. Esc in Insert mode keeps the draft and returns to Normal. Esc in Normal
mode discards the draft and returns to the property row.

| Normal mode key | Action |
| --- | --- |
| `w` / `e` / `b` | Move to the next word start / word end / previous word start. |
| `i` / `I` | Enter Insert mode at the cursor / first nonblank character. |
| `a` / `A` | Enter Insert mode after the cursor / at the end of the value. |
| `d` + word motion | Delete the affected text and stay in Normal mode. |
| `c` + word motion | Delete the affected text and enter Insert mode. |

For example, place the cursor on the `p` in `pay bill`. Typing `dw` leaves `bill` in Normal mode. Typing `cw` from the
same starting position lets the reader replace `pay` while keeping the space before `bill`.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Expanded panes have full borders and inset labels. Only border color marks focus. Explorer uses color for the
      open file and marks its cursor independently.
- [x] #2 The focus keys work in wide and narrow layouts. Focus stays put when the target pane is unavailable.
- [x] #3 Switching panes preserves the selected file and node, source position, property draft and editing mode.
- [x] #4 Source is read-only and keeps character, line and half-page movement within the selected passage.
- [x] #5 Explorer and Outline use j/k for visible rows and h/l for folding in place. Explorer arrows are unbound by
      default.
- [x] #6 Tab and `e` retain their property actions. Read-only rows stay read-only.
- [x] #7 Each navigation key can be remapped on its own. Different panes can reuse a key for different actions.
- [x] #8 Binding conflicts name the key and actions. The browser has no shortcut footer.
- [x] #9 The guide lists the default keys and shows how to remap one and choose the editing preset.
- [x] #10 Standard editing keeps direct entry, save and cancel. Both presets keep rejected drafts and show the reason.

- [x] #11 Vim editing shows the active mode and supports the listed motions, insert commands, save and cancel.
- [x] #12 Vim change and delete take word motions and give the results shown for `cw` and `dw`.
- [x] #13 Explorer starts collapsed. Space toggles one branch and z collapses every branch in the focused tree.
- [x] #14 The m key reduces the neighboring pane to one labeled horizontal line. Focusing it restores the split.
- [x] #15 In Source, j/k move by wrapped screen row. On property rows, j/k select the next or previous row.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Changed Markdown is formatted with rumdl
- [x] #2 README and specs match the new behavior
- [x] #3 OpenSpec change archived in the same PR when the task has one
- [x] #4 Record the maintainer’s final `just check` pass for code changes, or passing docs checks for prose.
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Resolve navigation bindings and preserve modifiers.
2. Separate pane focus and layout. Implement tree folds and wrapped source movement.
3. Add the Vim preset to the existing draft. Verify both presets and document the defaults.

The linked OpenSpec change holds the scenarios and implementation checklist.

4. Fix terminal key aliases, uppercase Unicode bindings, the opening prompt, compact hints and the initial Source cursor
   position. Cover each review finding with a regression test.

5. Index wrapped source rows for nearby movement and painting. Repair focus after every document reload, normalize
   editor events, show active navigation bindings and validate browser preferences by config location. Test the reported
   inputs and benchmark deep navigation.

6. Align both trees on hjkl navigation, replace the open-file underline with color and draw minimized panes as two-row
   frames. Verify remaps, short terminals and pane focus.

Remove the shortcut footer, use border color for focus, inset pane titles by one dash and draw each minimized pane on a
single line. Check rendered frames, editing state and paging.

Fix the third review findings. Verify translated characters and punctuation bindings, the editable row at height one,
and title and border colors across focus changes.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Implemented customizable browser navigation, tree folds, a read-only wrapped source cursor, and the standard and Vim
property editors. The fast gate passed 97 tests (50 core, 42 TUI, 5 CLI sync). The CLI terminal integration cases run in
the maintainer’s full suite. Full verification remains open pending the maintainer’s final just check.

Fixed all five review findings. The fast gate passed 102 tests, including five new regression tests for terminal key
aliases, Unicode shortcuts, the opening prompt, compact hints and cursor movement past a zero-width prefix.

Fixed the second review’s six findings. Source movement and cursor lookup at row 100,000 took 0.085 ms per key in the
optimized 4.4 MB probe, compared with 745 ms before the fix. The fast gate passed 106 tests. Checked the project-config
diagnostic and user-config sync through the CLI. Editor tests cover the AltGr event delivered by Crossterm. Native
Windows input and the maintainer’s full suite remain unverified.

Updated both tree keymaps, Explorer colors and minimized pane frames. The fast gate passed 110 tests. The maintainer’s
full suite remains pending.

Removed the shortcut footer, inset pane labels and switched minimized panes to one labeled border line. The fast gate
passed 108 tests. Full verification remains with the maintainer.

Fixed all four third-review findings. The fast gate passed 111 tests, including simulated Windows keyboard events. A
pseudo-terminal check confirmed that the focused title uses the default foreground and a one-row editor shows the value
and caret. Native Windows and the maintainer’s full suite remain unverified.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Implemented customizable pane and tree navigation, a read-only Source cursor, and standard and Vim property editing. The
final macOS run of `just check` passed formatting, Clippy, 360 Rust tests, the workspace build, and 11 recipe tests. All
28 browser integration tests passed. All 10 OpenSpec specs passed strict validation. Windows keyboard behavior was
covered by simulated events. Native Windows execution remains unverified.
<!-- SECTION:FINAL_SUMMARY:END -->
