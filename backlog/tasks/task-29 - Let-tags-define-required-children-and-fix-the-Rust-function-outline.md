---
id: TASK-29
title: Let tags define required children and fix the Rust function outline
status: To Do
assignee: []
created_date: '2026-11-30 22:14'
labels: []
dependencies:
  - TASK-28
type: feature
ordinal: 29000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A tag can give every node that uses it the same child structure. Rust functions need this so readers can find the return
type, generic parameters, parameters, and body in predictable places in the outline, even when a part is empty.

The Rust format plugin creates function nodes when it parses source code. This task covers that creation path. The
proposed name for the tag property that controls additional children is `allow-custom-children`.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A tag can declare named direct children. Every node using that tag has each declared child.
- [ ] #2 Every tag has a boolean property that allows or forbids direct children beyond those it declares.
- [ ] #3 With custom children allowed, a node can have additional direct children alongside the required ones.
- [ ] #4 With custom children forbidden, the declared children are the only direct children allowed.
- [ ] #5 Parsing Rust source creates one `return`, `generic-params`, `params`, and `body` child per `rust.fn` node.
- [ ] #6 `rust.fn` forbids custom children. Even `fn ping() {}` has exactly those four direct children.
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
