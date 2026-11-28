---
id: TASK-24
title: Refresh built-in plugins on install and move plugin management out of init
status: Done
assignee:
  - '@codex'
created_date: '2026-11-28 20:30'
updated_date: '2026-11-28 23:29'
labels: []
dependencies: []
references:
  - openspec/specs/ardent-layout/spec.md
  - openspec/specs/format-components/spec.md
  - openspec/changes/archive/2026-11-29-task-24-plugin-management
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
- [x] #1 On macOS and Linux, `just install` installs `ardent` with a shell script that runs without Python.
- [x] #2 The README’s `curl ... | sh` command installs Ardent and its built-ins from outside a source checkout.
- [x] #3 Installation creates `${XDG_CONFIG_HOME:-$HOME/.config}/ardent/plugins/` and installs Markdown and Rust there.
- [x] #4 Reinstalling refreshes outdated built-ins even at the same manifest version and preserves all other plugins.
- [x] #5 Init starts unchecked, edits existing enablement, never installs and fails without writes when headless.
- [x] #6 `ardent plugin ls` shows the name, version, and installation scope of each installed plugin.
- [x] #7 `ardent plugin install <name>` installs or refreshes the user copy. `--project` targets the project copy.
- [x] #8 `ardent plugin remove <name>` removes only the user copy. `--project` removes only the project copy.
- [x] #9 `ardent plugin` opens the picker and asks for per-user or project scope before showing the plugin checklist.
- [x] #10 The picker checks installed copies, installs chosen release packages and marks removals before confirmation.
- [x] #11 After reinstall, fresh init enabling user Markdown makes Tab show `checked: true` on a checked item.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Applicable checks in the AGENTS.md verification gate pass
- [x] #2 Changed Markdown is formatted with rumdl
- [x] #3 README and specs match the new behavior
- [x] #4 OpenSpec change archived in the same PR when the task has one
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Implement scoped package discovery and management, both interactive pickers, and the shell installer. Verify isolated
reinstalls, existing project settings, terminal behavior, macOS and Linux install paths, then run the project gate.

Fix the six PR review findings. Run picker installs before removals, retain valid inventory entries, inherit project
permissions, detach YAML aliases, and coordinate release readers with destination-wide installer publication. Add
regressions and rerun the full gate.

Fix shared installer publication and access, resolve picker availability by project precedence and plugin kind, and
preserve YAML merge sequences. Verify with overlapping installs, terminal regressions and the project gate.

Refresh bundled user plugins under one user lock, preserve the group of a non-setgid shared Cargo root during setup, and
remove inherited plugin entries from YAML merges. Verify with concurrent installations, two Linux users and init
regression tests.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The installer entry points ran on macOS and Linux against a locally served copy of the unpublished source. Reinstall
replaced the old 0.1.0 Markdown component and preserved other named packages. With Markdown selected in fresh init, the
terminal showed checked: true from the user copy. The CLI uses yaml-edit to retain comments and formatting when updating
project enablement.

PR review regressions cover a failed install with a pending removal, malformed manifests, shared project permissions
under umask 077, and YAML aliases. Installers and readers coordinate on the Cargo destination. Verified rollback,
overlapping installs, and a Linux reinstall by two different Unix users. Both installer entry points refreshed a
same-version component on macOS and Linux using a locally served source snapshot.

The second review added terminal regressions for project precedence, wrong-kind packages and YAML merge sequences.
Shared Cargo installs serialize publication through the user refresh and preserve destination permissions under umask
077. The macOS gate passed 268 Rust tests and 10 recipe tests. Both installer entry points refreshed the real release
packages from a local source snapshot.

One CLI operation now holds the user plugin lock across both bundled refreshes. Two real installations into different
Cargo destinations produced matching user packages. On Linux, two accounts with different primary groups installed into
a non-setgid 0770 root using their shared supplementary group and umask 077. Terminal tests cover disabling merged
entries, preserving sibling settings and retaining comments.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Separated project enablement from package installation. Installers refresh the bundled user packages on macOS and Linux.
Verified the original same-version Markdown regression in the terminal, both installation paths, the full workspace gate
and Windows cross-target Clippy.

Resolved the PR review findings and verified shared-destination installs with distinct Unix accounts. The full workspace
gate and installer regressions passed.

Verified the second review fixes with the full workspace gate and terminal regressions. On Linux, two distinct users
completed overlapping installs and each received both packages from one release. A fresh shared Cargo root and its next
reinstall retained group access under umask 077.

Verified all three third-round fixes. Concurrent installs into separate Cargo roots kept each user refresh within one
release. Two Linux accounts shared a fresh non-setgid Cargo root, and interactive init disabled inherited YAML
selections while preserving sibling settings. The final workspace gate passed 272 Rust tests and 11 installer recipe
tests.
<!-- SECTION:FINAL_SUMMARY:END -->
