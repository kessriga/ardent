---
id: TASK-54
title: Move Rust methods between inherent impl blocks
status: In Progress
assignee:
  - '@codex'
created_date: '2026-12-15 09:33'
updated_date: '2026-12-16 10:08'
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
Live rust-analyzer tests cover cross-file moves, generic constructors and recursive calls after staged edits. They check
the outline and agent previews, denied access, stale approval, cancellation, retained view entries and the resulting
node path. The moved fixtures also pass rustc.

The worker identifies inherent functions and rejects const parameter capture. Move preserves imports within a module and
hides destinations that require an unsupported edit. Tests cover raw identifiers in a private module and a repeated
`Clone` bound. A changed outline label must match the verified substitutions. Missing evidence blocks publication
without writing.

After the second review fixes, `just check-fast`, 215 guest tests, three packaging tests and strict OpenSpec validation
passed. The maintainer will run `just check` before finalization. Record that result and archive the OpenSpec change in
this PR.

The third review fixes reject conflicts across raw lifetimes and equivalent Unicode spellings, accept trailing commas in
generic arguments and verify parameter and trait path changes in the same predicate. The worker and Rust plugin share
`unicode-normalization` so they compare names consistently. After the fixes, `just check-fast`, 215 guest tests, three
packaging tests and all 20 strict OpenSpec checks passed. The full maintainer run is still pending.

The worker now distinguishes an inherent `main` from the binary entry point and resolves lifetime uses independently of
labels. A live test moves a method with both plain and raw lifetime uses and compiles the result. After these fixes,
`just check-fast` and strict OpenSpec validation passed. Separate checks with the worker, packaged component and `rustc`
covered 25 lifetime cases.
<!-- SECTION:NOTES:END -->
