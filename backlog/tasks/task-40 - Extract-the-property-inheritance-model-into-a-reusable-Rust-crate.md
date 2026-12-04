---
id: TASK-40
title: Extract the property inheritance model into a reusable Rust crate
status: To Do
assignee: []
created_date: '2026-12-04 10:18'
labels: []
dependencies:
  - TASK-36
type: task
ordinal: 40000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Extract the rules for resolving a concrete instance from its type, additional tags and local values into a workspace
crate. A caller should be able to ask which properties, named children and action declarations an instance inherits,
what value applies, and where each member came from. Ardent will use the same API as an external caller.

Keep source-specific decisions in Ardent. For example, the model can represent an inherited action and its local enabled
setting. The Rust format plugin determines whether a particular declaration can accept a visibility edit, and Ardent
checks permissions before executing it.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A small non-Ardent example uses the crate without an outline, format plugin, terminal, or project files.
- [ ] #2 Tests cover multiple bases, a shared ancestor reached twice, distinct same-named declarations, named-child
      defaults, per-instance overrides, and the contributing tag for each member.
- [ ] #3 Ardent consumes the crate for instance resolution. Existing property values, grouping, action availability and
      stored project data retain their behavior.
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
