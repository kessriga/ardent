---
id: TASK-69
title: Validate and publish one complete action through a shared executor
status: To Do
assignee: []
created_date: '2026-12-18 01:15'
updated_date: '2026-12-25 08:42'
labels: []
dependencies:
  - TASK-68
references:
  - AOM.md
  - openspec/specs/source-actions/spec.md
  - openspec/specs/stored-view-properties/spec.md
  - openspec/specs/sync/spec.md
  - >-
    backlog/decisions/decision-12 -
    Ardent-hosts-the-agent-and-applies-structural-source-actions.md
documentation:
  - backlog/docs/doc-3 - Ardent-architecture-migration-plan.md
  - backlog/docs/doc-4 - Ardent-architecture-analysis.md
type: task
ordinal: 69000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A source rename can rewrite stored fields and references outside the edited file. Preview and publication currently
reconstruct parts of that result separately. Use a Markdown heading rename with a stored value and an incoming reference
from another file to establish the contract for one atomic action. Other writers migrate separately.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A shared action crate checks one complete proposal for direct execution and reviewed execution.
- [ ] #2 Only a validated change can authorize one write. A preview or incomplete draft cannot authorize a write.
- [ ] #3 The proposal includes source, tag, view, declaration and reference changes and all input revisions.
- [ ] #4 Under lock, recheck grants, support, restrictions, preconditions and recorded reads, including absence.
- [ ] #5 Changed stored values or an expired time window can invalidate approval without a source change.
- [ ] #6 Missing values, failed calculations and invariant violations stay visible and repairable after saving.
- [ ] #7 Rejection preserves all authored files and leaves no pending write that sync could finish.
- [ ] #8 Fresh sync after publication reproduces the checked identities, values and references.
- [ ] #9 The fast gate changes each input before publication through both callers and permits unrelated edits.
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
Start with the creation checks from TASK-68. Capture each input’s identity and revision at lookup. Include missing
views, reference owners and numbered positions. Share the observations between review and execution. Keep the final
check under the source lock. Have storage consume the validated replacement once and clear rejected intents before
returning.
<!-- SECTION:PLAN:END -->
