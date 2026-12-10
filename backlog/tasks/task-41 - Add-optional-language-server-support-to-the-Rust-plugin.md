---
id: TASK-41
title: Add optional language server support to the Rust plugin
status: In Progress
assignee:
  - '@codex'
created_date: '2026-12-04 15:38'
updated_date: '2026-12-10 18:25'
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
  - openspec/changes/task-41-rust-lsp
type: feature
ordinal: 41000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A reader who renames a Rust method from the outline expects calls to that method to follow, even in another file. Two
types can define methods with the same spelling. Let the existing Rust format plugin package declare optional Language
Server Protocol (LSP) support so the language server can resolve the selected symbol. Ardent manages the connection and
source writes. The package supplies the Rust-specific settings. Users can enable the default server or choose a
compatible executable in User Settings. Project Settings cannot select an executable.

A command may invoke one semantic action or compose it with other actions. Use semantic rename as the first action with
a stable identifier and typed arguments. The selected declaration’s rename grant covers the approved edits to its
resolved references in files that Ardent’s project write policy permits. Other refactorings depend on the language and
selection. TASK-33 covers general command execution. For now, bind `r` in the source outline to semantic rename. TASK-39
owns workspace edit preview, approval and recovery.

Define shared LSP commands, their properties and the tags they need in the `lsp` namespace. Each plugin’s command
inherits the corresponding LSP declaration. Press `C` in the explorer or outline to browse the read-only Commands
outline. Like Settings, it groups entries by plugin and lets the reader inspect their properties.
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
- [ ] #9 One grant on the declaration covers reviewed edits to resolved callers in writable project files.
- [ ] #10 Plugin LSP commands inherit their properties and tags from command declarations in the `lsp` namespace.
- [ ] #11 Rust rename has a stable ID and inherits its identifier target and required new-name argument.
- [ ] #12 From the explorer or outline, `C` opens Commands grouped by plugin. Esc restores the original selection.
- [ ] #13 On Rust → Rename, `p` shows resolved properties, inherited tags and their declaring owners.
- [ ] #14 The Commands outline lists declared LSP commands offline and explains why they are unavailable.
- [ ] #15 Only User Settings can override the default server executable. A project cannot enable a server on its own.
- [ ] #16 If the project write policy excludes any proposed edit, Ardent names the path and rejects the whole rename.
- [ ] #17 The `C` catalog supports inspection only. Browsing or selecting a command never runs it.
- [ ] #18 On an eligible source outline node, `r` asks for the new name and opens the rename preview for approval.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 README and specs match the new behavior
- [ ] #2 OpenSpec change archived in the same PR when the task has one
- [ ] #3 Record the maintainer’s passing just check after the last code fix. For planning alone, run the docs checks.
- [ ] #4 Changed Markdown is formatted with rumdl.
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Use the OpenSpec change for the implementation sequence. After TASK-39 supplies reviewed workspace edits, add command
declarations and user opt-in, connect the language server, route rename through shared review, then add the browser
controls and verify the two-file rename.
<!-- SECTION:PLAN:END -->
