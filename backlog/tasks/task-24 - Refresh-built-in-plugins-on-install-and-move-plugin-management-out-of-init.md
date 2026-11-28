---
id: TASK-24
title: Refresh built-in plugins on install and move plugin management out of init
status: To Do
assignee: []
created_date: '2026-11-28 20:30'
labels: []
dependencies: []
references:
  - openspec/specs/ardent-layout/spec.md
  - openspec/specs/format-components/spec.md
priority: high
type: feature
ordinal: 24000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Reinstalling Ardent left older Markdown and Rust plugins in the user configuration directory. After a fresh
`ardent init` in `examples`, Tab showed nothing on a Markdown checkbox because the active plugin lacked inline
properties. The old and new components both reported version `0.1.0`.

Installing Ardent should make the matching built-in plugins available across projects. People should be able to
initialize a project independently and manage shared or project-specific plugins later.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 On macOS and Linux, `just install` installs `ardent` with a shell script that runs without Python.
- [ ] #2 The README’s `curl ... | sh` command installs Ardent and its built-ins from outside a source checkout.
- [ ] #3 Installation creates `${XDG_CONFIG_HOME:-$HOME/.config}/ardent/plugins/` and installs Markdown and Rust there.
- [ ] #4 Reinstalling refreshes outdated built-ins even at the same manifest version and preserves all other plugins.
- [ ] #5 `ardent init` only initializes `.ardent/`. It has no plugin prompts, plugin install flags, or package writes.
- [ ] #6 `ardent plugin ls` shows the name, version, and installation scope of each installed plugin.
- [ ] #7 `ardent plugin install <name>` installs or refreshes the user copy. `--project` targets the project copy.
- [ ] #8 `ardent plugin remove <name>` removes only the user copy. `--project` removes only the project copy.
- [ ] #9 `ardent plugin` opens the picker and asks for per-user or project scope before showing the plugin checklist.
- [ ] #10 The picker checks plugins installed in that scope, leaves missing ones unchecked, and installs the selection.
- [ ] #11 After reinstall and fresh init, Tab on a checked Markdown item shows `checked: true` with user plugins.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Applicable checks in the AGENTS.md verification gate pass
- [ ] #2 Changed Markdown is formatted with rumdl
- [ ] #3 README and specs match the new behavior
- [ ] #4 OpenSpec change archived in the same PR when the task has one
<!-- DOD:END -->
