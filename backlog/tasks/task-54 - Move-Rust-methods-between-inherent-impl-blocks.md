---
id: TASK-54
title: Move Rust methods between inherent impl blocks
status: In Progress
assignee:
  - '@codex'
created_date: '2026-12-15 09:33'
updated_date: '2026-12-16 08:43'
labels: []
dependencies:
  - TASK-38
references:
  - TASK-41
  - openspec/changes/task-54-move-rust-methods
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
- [x] #1 The outline and agent offer compatible inherent `impl` blocks and reject invalid direct requests.
- [x] #2 Moving a method between compatible blocks preserves its receiver, bounds, body, attributes and documentation.
- [x] #3 Check method calls and qualified calls such as `Engine::reset(&mut engine)`. Preserve unrelated methods.
- [x] #4 Reject a move if the receiver, a field access or a call cannot retain its meaning at the destination.
- [x] #5 Review all edits together and return the method’s new node path after sync. Cancellation writes nothing.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 The final summary records the maintainer's passing manual run of the full suite (just check) after the last fix
      when the AGENTS.md verification gate requires Cargo. For prose or planning changes only, the documentation checks
      passed.
- [x] #2 Changed Markdown is formatted with rumdl
- [x] #3 README and specs match the new behavior
- [ ] #4 OpenSpec change archived in the same PR when the task has one
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Extend Rust Move to methods and associated functions without a receiver. Offer the same compatible inherent `impl`
   blocks to the outline and agent. Recheck direct requests.
2. Verify the resolved type and bounds. Rewrite only bound uses of equivalent generic parameters with different names.
   Reject ambiguous mappings, name capture and changes to field access or call targets that cannot be repaired safely.
3. Review all edits together. Keep the original block even when empty. Test cancellation, unchanged unrelated callers
   and the new node path after sync.
4. Rebuild the Rust package, update the guides and verify the change using the project gate.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Live rust-analyzer tests passed for a cross-file method, a generic constructor and a recursive method after an earlier
agent edit. They check the outline and agent previews, denied access, stale approval, cancellation, retained view
entries and the resulting node path. The moved fixtures also pass rustc. The native guest suite and all three packaging
tests passed.

The final code passed `just check-fast`. The maintainer will run `just check` before finalization. Record that result
and archive the OpenSpec change in this PR.

The review fixes preserve imports within a module and reject moves that would let a const parameter capture a binding.
The worker identifies inherent functions. The host checks each substitution against the resolved declarations and hides
destinations that require an unsupported edit. After the fixes, `just check-fast`, 214 guest tests, three packaging
tests and strict OpenSpec validation passed.
<!-- SECTION:NOTES:END -->
