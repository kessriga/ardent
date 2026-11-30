---
id: TASK-30
title: Create source nodes from the outline through tag-defined actions
status: To Do
assignee: []
created_date: '2026-11-30 22:22'
labels: []
dependencies:
  - TASK-28
type: feature
ordinal: 30000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers need a way to make small edits to source files from the outline. A node’s tags determine which edits make sense
there. For example, a reader can select a Rust `impl` block and create a function inside it.

The action verbs identified so far are `create`, `move`, and `delete`. This task implements `create`. The parameters and
behavior of `move` and `delete` are future work.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A tag can declare a list of permitted actions. Each action consists of a verb and its parameters.
- [ ] #2 The outline offers only actions declared by the selected node’s tags.
- [ ] #3 A `create` action takes exactly one parameter, the type of the child node to create.
- [ ] #4 The tag for Rust `impl` blocks declares `create rust.fn`.
- [ ] #5 Running `create rust.fn` adds a function inside the selected `impl` block and preserves the surrounding source.
- [ ] #6 After sync, the new function appears as a `rust.fn` child of that same `impl` block.
- [ ] #7 Requesting a `create` action that the node’s tags do not permit leaves the source unchanged.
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
