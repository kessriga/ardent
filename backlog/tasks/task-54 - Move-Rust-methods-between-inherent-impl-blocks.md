---
id: TASK-54
title: Move Rust methods between inherent impl blocks
status: To Do
assignee: []
created_date: '2026-12-15 09:33'
labels: []
dependencies:
  - TASK-38
references:
  - TASK-41
type: feature
ordinal: 54000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A reader may want to move a method to another `impl` block in the same crate. A different receiver type or set of
generic bounds can change what `self` means and which method a call selects. Extend Rust Move to handle these cases
separately from trait members.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The outline and agent offer compatible inherent `impl` blocks and reject invalid direct requests.
- [ ] #2 Moving a method between compatible blocks preserves its receiver, bounds, body, attributes and documentation.
- [ ] #3 Check method calls and qualified calls such as `Engine::reset(&mut engine)`. Preserve unrelated methods.
- [ ] #4 Reject a move if the receiver, a field access or a call cannot retain its meaning at the destination.
- [ ] #5 Review all edits together and return the method’s new node path after sync. Cancellation writes nothing.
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
