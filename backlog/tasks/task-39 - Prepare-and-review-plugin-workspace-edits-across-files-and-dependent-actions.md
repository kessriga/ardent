---
id: TASK-39
title: Prepare and review plugin workspace edits across files and dependent actions
status: In Progress
assignee:
  - '@codex'
created_date: '2026-12-02 22:45'
updated_date: '2026-12-11 01:09'
labels: []
milestone: m-4
dependencies:
  - TASK-36
references:
  - TASK-33
  - openspec/changes/task-39-workspace-edits
type: feature
ordinal: 39000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A semantic rename can change a declaration and dozens of callers. Readers need to see the affected locations before
approval and know what reached disk. Give plugins a shared action interface for describing, discovering and preparing
changes against a project snapshot. Use a Rust language-server rename as the multi-file example.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Create, set and semantic rename share action IDs, typed arguments, addressable results and preparation.
- [ ] #2 Preparation returns revision-bound workspace edits without changing source.
- [ ] #3 Show every replacement by file and enclosing node. Use line locations for files without an outline.
- [ ] #4 Preview dependent actions on the projected workspace using the actual results of earlier steps.
- [ ] #5 Apply only approved edits within each action’s write permissions. A stale revision requires a new preview.

- [ ] #6 Report applied, skipped and failed edits. Test recovery from a partial write and preserve unrelated changes.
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
