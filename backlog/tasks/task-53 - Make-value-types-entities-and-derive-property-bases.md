---
id: TASK-53
title: Make value types entities and derive property bases
status: Done
assignee:
  - '@codex'
created_date: '2026-12-12 21:39'
updated_date: '2026-12-12 23:00'
labels: []
dependencies: []
references:
  - TASK-32
  - TASK-33
  - openspec/changes/archive/2026-12-13-task-53-type-entities
documentation:
  - AOM.md
type: feature
ordinal: 53000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Let built-in and plugin types describe themselves and supply the prototype of any property that holds their values. A
project DateTime property should inherit the same behavior as a Markdown deadline without plugin-specific rules in
Ardent.

Use base for direct inheritance and type for the value a property holds. Update the examples and bundled plugins in
place. This breaking change needs no compatibility aliases or migration.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The inspector and tag catalog expose built-in and plugin type entities under the type prototype.
- [x] #2 Root declares base. Properties declare type. Configuration, formulas and inspection agree on both names.
- [x] #3 A type supplies a property prototype or defaults to the ordinary property prototype.
- [x] #4 A new DateTime property and a Markdown deadline inherit the same plugin property prototype.
- [x] #5 Changing a property’s type removes old inherited behavior and preserves independent tags.
- [x] #6 Invalid references and cycles report a diagnostic. Invalid edits preserve saved data.
- [x] #7 Examples, tests, bundled packages, the glossary and specs use the new names.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Changed Markdown is formatted with rumdl
- [x] #2 README and specs match the new behavior
- [x] #3 OpenSpec change archived in the same PR when the task has one
- [x] #4 Record the passing final `just check` after the last fix.
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Specify the new vocabulary, type metadata and derived property bases. Map readers and writers across the workspace.
2. Update declarations, configuration, plugins, inspectors and tests. Verify built-in and DateTime inheritance.
3. Refresh examples and guides, review the diff, run the project checks and archive the change.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Built-in types use the system namespace. A provider can name a local property prototype. Both a project date and a
Markdown deadline resolve to `#datetime.date-property` through `#datetime.DateTime`. The Inspector tests exercise
creation, the two links and the type catalog. The core tests cover switching to String, rejecting obsolete keys and
preserving valid declarations on failure.

Guest tests and both packaging tests passed. The bundled datetime component and the markdown-task and Rust manifests use
the updated contracts. Existing installations need refreshed packages and manually updated declarations. The command
interface remains in TASK-33.

The fast gate passed with a clean temporary XDG_CONFIG_HOME. A user-installed markdown-task manifest still uses the
previous member key. The project date, Markdown deadline, CEL base lookup and Rust rename tests passed. Markdown
formatting and strict OpenSpec validation passed. The maintainer will run `just check` before archiving and closing this
task in the same PR.

PR review plan: register value namespaces during configuration parsing, resolve standalone property bases during
inheritance, and isolate provider failures in action discovery. Verify with real package manifests, a saved type change
and reopen, and a broken provider beside an unrelated source action. Align the README and OpenSpec ownership rules.

Addressed the six review findings. The fast gate passed with a temporary XDG_CONFIG_HOME, including tests for direct and
transitive provider namespaces, saved type changes on a standalone property and actions with an unavailable provider. In
the Inspector, navigation opened the DateTime entity and a cyclic edit left the configuration unchanged. With the
previous datetime component, sync diagnosed the mismatch and Markdown action discovery returned the same choices. The
README and OpenSpec now agree on base, type and host-owned declarations. The maintainer still owns the final gate.

Two parallel runs hit project lock contention in different workspace tests. One also failed the Rust module move
recovery assertion. All three passed with one Rust test thread. The deadline browser tests now wait for the saved date
in the view file and on screen. The final run used a temporary XDG_CONFIG_HOME with the usual rumdl.toml so older
installed plugins could not affect tests and the formatter kept its reflow settings.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Built-in and plugin value types now appear under `#system.type`. Properties derive their base from the selected type. A
project DateTime and a Markdown deadline both inherit `#datetime.date-property`. Existing projects need updated
declarations and packages.

The delegated `RUST_TEST_THREADS=1 just check` passed after the last fix on 2026-12-13. Formatting, Clippy, the
workspace build, 1,257 workspace tests and 11 recipe tests passed. Seven harness helpers run through other tests. The
guest workspace passed 186 tests and both packaging tests passed. Synced five specs, archived the change and passed
strict OpenSpec validation.
<!-- SECTION:FINAL_SUMMARY:END -->
