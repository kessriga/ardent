---
id: TASK-51
title: Browse and edit one file without opening a project
status: To Do
assignee: []
created_date: '2026-12-09 20:50'
labels: []
dependencies: []
references:
  - openspec/specs/outline-browser/spec.md
  - openspec/specs/source-actions/spec.md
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
- [ ] #1 An explicit path in `ardent browse <file>` opens only that file, inside or outside an Ardent project.
- [ ] #2 Running `ardent` or `ardent browse` without a file still opens the project browser.
- [ ] #3 The matching format plugin supplies the outline, source preview and properties available through `p`.
- [ ] #4 The outline edit key follows the selected node’s effective `edit-action`. An empty action opens no editor.
- [ ] #5 Saving a permitted edit updates the source file. A stale edit preserves intervening changes.
- [ ] #6 Single-file mode creates no project or stored annotations and does not offer project tag assignments.
- [ ] #7 Another browser view can open the same file mode and inspect or edit its source nodes without invoking the CLI.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 The final summary records the maintainer's passing manual run of the full suite (just check) after the last fix
      when the AGENTS.md verification gate requires Cargo. For prose or planning changes only, the documentation checks
      passed.
- [ ] #2 Changed Markdown is formatted with rumdl
- [ ] #3 README and specs match the new behavior
- [ ] #4 OpenSpec change archived in the same PR when the task has one
<!-- DOD:END -->
