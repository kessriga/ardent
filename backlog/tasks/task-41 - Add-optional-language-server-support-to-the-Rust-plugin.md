---
id: TASK-41
title: Add optional language server support to the Rust plugin
status: To Do
assignee: []
created_date: '2026-12-04 15:38'
updated_date: '2026-12-04 15:39'
labels: []
milestone: m-4
dependencies:
  - TASK-39
references:
  - TASK-36
  - TASK-33
  - decision-12
  - >-
    https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#textDocument_rename
  - >-
    https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#textDocument_codeAction
type: feature
ordinal: 41000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A reader who renames a Rust method from the outline expects calls to that method to follow, even in another file. Two
types can define methods with the same spelling. Let the existing Rust format plugin package declare optional Language
Server Protocol (LSP) support so the language server can resolve the selected symbol. Ardent manages the connection and
source writes. The package supplies the Rust-specific settings.

A command may invoke one semantic action or compose it with other actions. Use semantic rename as the first action with
a stable identifier and typed arguments. Other refactorings depend on the language and selection. TASK-33 covers
commands, and TASK-39 owns workspace edit preview, approval and recovery. Specify how a rename grant covers edits at
distant call sites before enabling writes.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The Rust package declares rust-analyzer as its default and accepts a compatible server override.
- [ ] #2 Rust outlines and structural actions work when LSP is disabled or the server is unavailable.
- [ ] #3 The host negotiates server capabilities. The scanner keeps its sandbox. Core has no Rust refactoring catalog.
- [ ] #4 The outline and agent can request rename on the selected identifier with the same grant and typed arguments.
- [ ] #5 A two-file rename updates resolved calls and preserves calls to another method with the same name.

- [ ] #6 A stale or unauthorized edit rejects the whole rename. The host applies the approved preview and syncs.
- [ ] #7 Interactive discovery lists the refactorings the server offers for the selected range.
- [ ] #8 Grants and saved commands use stable action IDs and argument contracts. Display titles confer no permission.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 README and specs match the new behavior
- [ ] #2 OpenSpec change archived in the same PR when the task has one
- [ ] #3 Record the maintainer’s passing just check after the last code fix. For planning alone, run the docs checks.
- [ ] #4 Changed Markdown is formatted with rumdl.
<!-- DOD:END -->
