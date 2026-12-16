---
id: TASK-61
title: Let tags require local and inherited properties
status: In Progress
assignee:
  - '@codex'
created_date: '2026-12-16 10:44'
updated_date: '2026-12-16 22:53'
labels: []
dependencies:
  - TASK-62
  - TASK-63
references:
  - TASK-60
  - AOM.md
  - openspec/specs/node-tags/spec.md
  - openspec/specs/ardent-schemas/spec.md
  - openspec/specs/outline-browser/spec.md
  - wit/format.wit
  - openspec/changes/task-61-tag-requirements
  - openspec/specs/computed-node-properties/spec.md
  - openspec/specs/source-actions/spec.md
type: feature
ordinal: 61000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A property can be optional in one context and required in another. In TASK-60, a one-off task can omit its due date. A
recurring task needs the same date before it can advance its schedule. Today the property declaration sets one rule for
every use.

Move that choice to the tag with `⁘system.tag.requires`. Retire `⁘system.property.required`. Keep the existing rules for
action arguments, tag applications and fields of composite values. TASK-60 owns the task plugin and scheduling behavior.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A tag can require local or inherited properties by qualified name in `requires`.
- [ ] #2 Ardent rejects an unavailable property reference and names the tag and property.
- [ ] #3 `requires` uses `union` across `base` and `tags`. Descendants cannot drop inherited requirements.
- [ ] #4 Test that `#task.recurring` requires `⁘task.task.due` while `#task.task` alone leaves it optional.
- [ ] #5 On creation or tag assignment, prompt once per missing required value across all paths. Prefill valid defaults.
- [ ] #6 Valid local, inherited and derived values need no prompt. Canceling leaves the node and its views unchanged.
- [ ] #7 Edits cannot clear a required value. Lifting the last requirement preserves the value and allows clearing it.
- [ ] #8 The Inspector distinguishes local and inherited requirements and names every tag that requires the property.
- [ ] #9 Built-in, plugin and project requirements still apply. Docs explain how to update old declarations.
- [ ] #10 The property editor and saved property declarations no longer use the per-property `required` flag.
- [ ] #11 Adding a requirement to a tag fills missing values on existing nodes with a valid property or type default.
- [ ] #12 Test 100 existing nodes. A valid default needs no prompt or per-node copy. Existing values stay intact.
- [ ] #13 For an absent or invalid default, ask once per property for a replacement valid for all affected nodes.
- [ ] #14 Canceling or invalid input leaves declarations and values intact. Saved edits survive sync and reopen.
- [ ] #15 Mark required properties with `*` in the property list and inline. Remove the mark with the last requirement.
- [ ] #16 Change the default from 5 to 7. After sync and reopen, 100 nodes that received 5 keep it. New drafts offer 7.
- [ ] #17 Only the local list is editable. The formula of `⁘system.tag.requires` stays fixed at `union(this)`.
- [ ] #18 Reject required formulas that read optional properties, even indirectly, when declarations change.
- [ ] #19 Each initialized node owns its value through provider edits and can restore valid inheritance independently.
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

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Specify requirements, formula checks and initialization. Review storage and migration before implementation.
2. Apply the reviewed change with tests for inheritance, creation, edits and persistence.
3. Verify the behavior, update documentation and archive the change after the final checks.
<!-- SECTION:PLAN:END -->
