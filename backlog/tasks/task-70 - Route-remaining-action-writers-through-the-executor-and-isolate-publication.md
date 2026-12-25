---
id: TASK-70
title: Route remaining action writers through the executor and isolate publication
status: To Do
assignee: []
created_date: '2026-12-18 01:16'
updated_date: '2026-12-25 08:42'
labels: []
dependencies:
  - TASK-69
references:
  - AOM.md
  - openspec/specs/source-actions/spec.md
  - openspec/specs/commands/spec.md
  - openspec/specs/hosted-agent/spec.md
  - openspec/specs/stored-view-properties/spec.md
  - openspec/specs/sync/spec.md
  - openspec/specs/node-tags/spec.md
documentation:
  - backlog/docs/doc-3 - Ardent-architecture-migration-plan.md
  - backlog/docs/doc-4 - Ardent-architecture-analysis.md
type: task
ordinal: 70000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Every writer must preserve the same rules without reconstructing the validation policy for each entry point. Extend the
single-action contract to the remaining writer families and leave publication, conflicts and recovery with storage.
Cover phases 6 and 7 of DOC-3. A change to the recovery protocol or a standalone storage crate needs its own scope
review.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Each writer records its reads, uses the executor and publishes a validated change only once.
- [ ] #2 Supported callers agree on the decision, receiver, rule and proposed effects for identical inputs.
- [ ] #3 Commands recheck after prompts. Direct calls cannot bypass validation. Standalone edits need no project.
- [ ] #4 Moves check both parents, descendants and rewritten references. Ambiguous assignments block unsafe edits.
- [ ] #5 Tests cover renumbering, inherited defaults, rule edits, diagnostics and atomic edits to several values.
- [ ] #6 Hosted plans check each projected step, repeat checks after approval and recheck each action at execution.
- [ ] #7 Early rejection preserves all files. Later rejection reports completed steps and skips the rest.

- [ ] #8 Expiry blocks a new action. Interrupted writes resume safely, preserving external edits and old receipts.
- [ ] #9 Headless tests cover preview, publication, rejection and recovery. Storage owns locks, writes and recovery.
- [ ] #10 Remove duplicate policy, reconstructed input lists and old writers. Incremental results match fresh sync.
- [ ] #11 Record the crate map, performance comparison and decision on storage extraction.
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
Migrate the writer families in DOC-3 order. For each family, carry the observations from the original reads through
review, staging and execution. Advance only revisions published by an earlier approved step. Test stale and missing
caches against live owners, external edits just before publication, unrelated edits and recovery. Remove each old
publication path when both callers pass.
<!-- SECTION:PLAN:END -->
