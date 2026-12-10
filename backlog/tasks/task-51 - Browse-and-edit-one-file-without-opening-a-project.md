---
id: TASK-51
title: Browse and edit one file without opening a project
status: Done
assignee:
  - '@codex'
created_date: '2026-12-09 20:50'
updated_date: '2026-12-10 00:50'
labels: []
dependencies: []
references:
  - openspec/specs/outline-browser/spec.md
  - openspec/specs/source-actions/spec.md
  - openspec/changes/archive/2026-12-10-task-51-single-file-browse
type: feature
ordinal: 51000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A reader who wants to inspect or edit one structured file should be able to open it directly without initializing an
Ardent project. Give CLI callers and the Settings browser the same single-file mode. The format plugin supplies the
outline, properties and source edits for the actual file.

TASK-50 will use this mode for the project and user configuration files. TASK-50 owns the S-key cycle, provider grouping
and scope-specific configuration validation. This task can be developed on main using a format already available there,
such as Rust or Markdown.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 An explicit path in `ardent browse <file>` opens only that file, inside or outside an Ardent project.
- [x] #2 Running `ardent` or `ardent browse` without a file still opens the project browser.
- [x] #3 The matching format plugin supplies the outline, source preview and properties available through `p`.
- [x] #4 The outline edit key follows the selected node’s effective `edit-action`. An empty action opens no editor.
- [x] #5 Saving a permitted edit updates the source file. A stale edit preserves intervening changes.
- [x] #6 Single-file mode creates no project or stored annotations and does not offer project tag assignments.
- [x] #7 Another browser view can open the same file mode and inspect or edit its source nodes without invoking the CLI.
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
Follow the linked OpenSpec checklist. Open the explicit file with its matching user-installed format, inspect and edit
its source nodes, then verify the same operations through an embedded caller with a candidate validator. Use the
packaged Rust format for end-to-end coverage.

Address the review findings by preserving files displaced during publication, honoring the primary editor and active
theme, checking platform-specific signal handling, and exercising a real embedded edit and rejected save through the
terminal.

Keep drafts open across invalid theme settings, restore project filesystem compatibility, correct Windows ownership and
stream checks, expose per-node source actions, and preserve hint settings when returning from an embedded file. Verify
with the review gate.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Implemented single-file browsing for the CLI and embedded Settings callers. The caller can supply a known format and
validate the complete candidate before saving. Terminal and file tests cover format selection, source edits, stale
drafts, replacement files and competing sessions. On macOS, just check-fast passed all 554 tests after the last review
fix. Strict OpenSpec validation passed all 16 items. The maintainer’s full just check and the OpenSpec archive remain
pending.

After review, single-file browsing honors the active theme and the format’s declared property editor. The embedded
terminal test opens a real Rust file, displays a validator rejection, saves a valid edit, and returns to the selected
parent node. The shared writer checks the displaced file and its metadata, restores a conflicting version, and retains
recovery files and project receipts when necessary. The final macOS just check-fast passed all 561 tests. The Windows
signal handling passed a reduced cross-target compiler check. Windows file replacement and rollback still need a Windows
runtime. The maintainer’s full just check and archive remain pending.

The second review fixed draft recovery after malformed theme YAML, per-node source action inspection, and shortcut hints
when returning to the caller. Project saves on filesystems without atomic exchange now verify the staged candidate and
recheck the live file before the ordinary rename. Single-file saves still require guarded replacement. Windows rollback
checks the candidate owner and group separately from the displaced access list. Named-stream hashes share a 64 MiB
budget. Native NTFS rollback remains unverified on this macOS host. A stream that grows during the native staging copy
can consume more space before verification rejects it.

After all six fixes, just check-fast passed 566 tests on macOS, including both terminal regressions. All 16 strict
OpenSpec validations passed. The full just check remains for finalization.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
TASK-51 adds project-free browsing and guarded source edits for one file. The CLI uses the matching user-installed
format plugin. Embedded callers can use a known format and validate candidate bytes before saving. TASK-50 can use the
same browser for Settings.

The maintainer delegated the final macOS run of just check. Formatting, Clippy, 1,060 Rust workspace tests, the
workspace build and all 11 recipe tests passed. The ordinary harness skips one terminal fixture that its parent
integration test runs separately. The terminal tests exercised standalone and embedded editing, validator rejection,
draft recovery, and return to the caller. Native Windows rollback remains unverified.

Archived the completed OpenSpec change and synced five requirements with eleven scenarios into the outline-browser and
source-actions specifications.
<!-- SECTION:FINAL_SUMMARY:END -->
