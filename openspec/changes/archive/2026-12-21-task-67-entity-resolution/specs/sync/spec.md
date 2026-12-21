# Sync diagnostics

## ADDED Requirements

### Requirement: Reuse per-file diagnostics across sync runs

After a complete sync, Ardent SHALL persist per-file requirement and invariant diagnostics under `.ardent/cache/`,
including successful checks with no warnings. When one independent file changes, the next `ardent sync` process SHALL
skip those evaluations for files whose inputs it can verify as unchanged. It SHALL report the same warnings in the same
order, with the same exit status, as full evaluation of the current project.

#### Scenario: Repair one file and keep another file's warning

- **GIVEN** a sync reports a missing required value in `a.md` and an invariant violation in `b.md`
- **AND** the project has 49 other valid files and all 51 files have independent calculations and invariants
- **WHEN** a reader repairs only `a.md` and runs `ardent sync` in a new process
- **THEN** sync checks `a.md` and skips the other 50 files' calculations and invariants
- **AND** it reports only the violation in `b.md`, once, and exits successfully

#### Scenario: Browse between sync runs

- **GIVEN** sync has checked 51 independent files
- **WHEN** a reader edits one file, opens the browser and runs sync again
- **THEN** sync checks the edited file and reuses the other 50 files' diagnostics after verifying their inputs
- **AND** the warnings match a full evaluation of the same files

#### Scenario: Combine new and repeated warnings

- **GIVEN** two files have warnings and a project tag violates an invariant
- **WHEN** an edit adds a violation to a third file and the reader runs sync again
- **THEN** the warnings identify the same rules, properties and targets in the same order as a run with an empty
  diagnostics cache
- **AND** the project tag violation appears once

### Requirement: Recheck every affected file

Sync SHALL check the current inputs after resolving anchors, references and view entries. It SHALL discard obsolete
diagnostics and recheck each affected file, including files whose source bytes have not changed. If sync cannot
establish which files a change affects, it SHALL run full evaluation. Cached diagnostics SHALL never supply an action
decision.

#### Scenario: Change a stored value without editing a source file

- **GIVEN** an invariant reads a calculated value on a child and a stored view entry supplies one of its inputs
- **WHEN** a reader changes only that view entry and runs sync
- **THEN** the parent's warning reflects the new value even when sync reports zero scanned files

#### Scenario: A calculated reference loses its target

- **GIVEN** a required formula returns a reference to a node in another file
- **WHEN** the reader removes that node and runs sync without editing the referring file
- **THEN** sync reports the failed requirement on the referring node
- **AND** the warning clears when sync finds the eligible target again

#### Scenario: A project tag loses a calculated reference target

- **GIVEN** a required formula on a project tag returns a reference to a heading and no node uses that tag
- **WHEN** a reader removes the heading outside Ardent and runs sync twice
- **THEN** each run reports the failed requirement once with the tag, property and target
- **AND** restoring the heading clears the warning

#### Scenario: Change shared inputs

- **WHEN** a change to a declaration, tag assignment, rule or provider affects several nodes and the reader runs sync
- **THEN** sync reports the current violations on every affected node, including nodes without local tag assignments
- **AND** it drops warnings for requirements and rules that no longer apply

#### Scenario: A move changes which node owns a warning

- **GIVEN** a node with a failing invariant moves between files and a sibling takes its former node path
- **WHEN** sync finishes resolving the moved view entries and references
- **THEN** the warning follows the failing node and the sibling has only its own diagnostics
- **AND** a later sync after removal of the failing node omits its warning

#### Scenario: Recheck an action after a clean sync

- **WHEN** a sync reports no violations but the current time or a supplied argument fails an action precondition
- **THEN** the action fails before any write and identifies the precondition

### Requirement: Rebuild unverified diagnostics safely

Sync SHALL evaluate from current inputs when diagnostic records are missing, malformed, incompatible or stale. It SHALL
preserve the existing error behavior for unreadable inputs and SHALL NOT mark an incomplete check as successful.
Rebuilding diagnostics SHALL require no migration of schema 1 configuration or authored views.

#### Scenario: Discard unusable cache data

- **WHEN** the reader deletes the cache, truncates the record, changes a cached warning without updating its checksum,
  supplies malformed data or runs with an older incompatible record
- **THEN** the next sync reproduces the current warnings and rebuilds reusable diagnostics
- **AND** in an otherwise unchanged project the source files, configuration and authored views retain their bytes

#### Scenario: A view becomes unreadable

- **GIVEN** a previous sync checked two files successfully
- **WHEN** one tag view becomes unreadable and the other file acquires an invariant violation
- **THEN** sync reports the read error and the readable file's violation
- **AND** after the reader repairs the view, sync reports the same diagnostics as full evaluation of the repaired
  project
