---
id: TASK-58
title: Outline and edit TOML files with a format plugin
status: To Do
assignee: []
created_date: '2026-12-15 22:32'
updated_date: '2026-12-15 22:33'
labels: []
dependencies: []
references:
  - guests/README.md
  - openspec/specs/outline/spec.md
type: feature
ordinal: 58000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers need to navigate configuration files by table and key, including repeated tables with the same name. Editing one
setting should leave the rest of the file familiar and keep comments attached to the right settings. This applies to
ordinary TOML files as well as Cargo manifests.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Open a TOML file on its own or in a project. Navigate tables, keys, arrays and arrays of tables.
- [ ] #2 Give repeated entries distinct node paths. Distinguish a quoted key containing a dot from a dotted key.
- [ ] #3 Show the selected value and its TOML type in the inspector.
- [ ] #4 A permitted value edit preserves comments, ordering and unrelated source bytes.
- [ ] #5 Report invalid TOML. Reject edits that introduce invalid syntax or duplicate keys before writing.
- [ ] #6 Test nested and inline tables, multiline strings, repeated tables and round-trip edits.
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
