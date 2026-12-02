---
id: TASK-37
title: Delete a permitted source subtree from the outline or hosted agent
status: To Do
assignee: []
created_date: '2026-12-02 17:01'
labels: []
milestone: m-4
dependencies:
  - TASK-36
references:
  - decision-12
  - TASK-31
  - TASK-33
type: feature
ordinal: 37000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A reader or agent needs to remove a complete source node while preserving its surroundings. Use a Rust function with
attached documentation, attributes and a body to exercise the delete contract. The user or agent handles any remaining
uses of the deleted function.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Both callers discover a zero-argument delete action only for a granted subtree the format plugin can remove.
- [ ] #2 Discovery names the subtree scope. The outline requests confirmation. Cancelling leaves the file intact.
- [ ] #3 An agent can submit a complete delete request without an interactive prompt.
- [ ] #4 Deletion removes the full plugin-defined extent and required separators while preserving unrelated bytes.
- [ ] #5 Before writing, Ardent rescans the candidate and checks the removal, source revision, grants and format.
- [ ] #6 Ardent rejects file roots, stale or denied targets, invalid candidates and extra arguments without writing.
- [ ] #7 After sync both callers receive the surviving parent’s node path and the outline selects that parent.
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
