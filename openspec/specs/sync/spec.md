# sync Specification

## Purpose

Defines the `ardent sync` command: how a sync finds the tracked files whose structure is stale, re-scans them, writes
their structure files, deletes the structure files of files that are no longer tracked, and reports problems. The rules
follow decision-2. M1 has no views, so this sync has no links to re-resolve.

## Requirements

### Requirement: Sync command

`ardent sync` SHALL run a sync in the project of the working directory. It SHALL write a structure file for each tracked
file that has a format plugin, and SHALL print one summary line with the number of tracked files and the number of files
it scanned.

#### Scenario: First sync

- **WHEN** a person runs `ardent sync` in a new project with the Markdown component installed that holds `README.md` and
  `docs/spec.md`
- **THEN** `.ardent/cache/files/README.md/structure.yaml` and `.ardent/cache/files/docs/spec.md/structure.yaml` exist
- **AND** the command prints that it tracks 2 files and scanned 2, and exits with status 0

### Requirement: Unchanged files

A sync SHALL NOT scan a tracked file again when its structure file has the current schema, the stamp has the format
name, version, and format hash of the current plugin and the size and modification time of the file, and the
modification time of the file is earlier than the modification time of its structure file.

#### Scenario: Second sync

- **WHEN** a person runs `ardent sync` twice and changes no file between the runs
- **THEN** the second run reports 0 scanned files
- **AND** every structure file keeps its content byte for byte

### Requirement: Changed files

When the size or the modification time of a tracked file differs from its stamp, a sync SHALL hash the file. When the
hash equals the stamp, the sync SHALL write the new size and time into the stamp and keep the nodes. When the hash
differs, the sync SHALL scan the file again and replace its structure file.

#### Scenario: Touched file

- **WHEN** a person changes the modification time of `README.md` and not its content, and runs `ardent sync`
- **THEN** the stamp of `README.md` has the new `mtime` and the old `hash`, and its nodes are unchanged

#### Scenario: Edited file

- **WHEN** a person adds a heading to `README.md` and runs `ardent sync`
- **THEN** the structure file of `README.md` lists the new heading and has the new `hash`

### Requirement: Edits within one clock tick

When the modification time of a tracked file is not earlier than the modification time of its structure file, a sync
SHALL hash the file as if its stamp differed. A coarse clock can give an edit that keeps the size of the file the
modification time of the content that the last sync read.

#### Scenario: Edit within one clock tick

- **WHEN** an edit keeps the size of `README.md`, and a coarse clock gives `README.md` and its structure file the
  modification time of the old content
- **THEN** the next sync scans `README.md` again

### Requirement: Changed format plugin

When the format name, the format version, or the format hash in a stamp differs from the plugin that tracks the file
now, a sync SHALL scan the file again.

#### Scenario: Older plugin version

- **WHEN** the structure file of `README.md` has `format_version: 0.0.9`, and the installed Markdown component has
  version `0.1.0`
- **THEN** the next sync scans `README.md` and writes `format_version: 0.1.0`

#### Scenario: Structure from a native plugin

- **WHEN** a file has a structure stamped with the old native plugin hash and its component is now installed
- **THEN** sync scans the file again and writes the digest of the installed component even when the source metadata and
  plugin version match

### Requirement: Invalid structure file

When a structure file is not valid YAML, has an unknown schema, or has a key that the schema does not define, a sync
SHALL scan the source file again and replace the structure file.

#### Scenario: Broken structure file

- **WHEN** a person replaces `.ardent/cache/files/README.md/structure.yaml` with the text `nodes: [`
- **THEN** the next sync writes a valid structure file for `README.md`

### Requirement: Stale structure files

A sync SHALL delete each structure file whose source file is not tracked, and SHALL remove each directory under
`.ardent/cache/files/` that becomes empty. When the sync cannot read a directory of the project, it SHALL report the
directory, SHALL delete no structure file, and the command SHALL exit with status 1. The same deletion rule SHALL apply
if an enabled component fails manifest verification and discovery is incomplete.

#### Scenario: Deleted source file

- **WHEN** a person deletes `docs/spec.md` and runs `ardent sync`
- **THEN** `.ardent/cache/files/docs/` no longer exists

#### Scenario: Unreadable directory

- **WHEN** the sync cannot read the directory `docs/`, which holds the tracked file `docs/spec.md` from the last sync
- **THEN** the sync reports `docs/`
- **AND** `.ardent/cache/files/docs/spec.md/structure.yaml` still exists

### Requirement: Deletion before scans

A sync SHALL delete stale structure files before it writes structure files. A file renamed to another letter case then
gets a structure file under its new name, also on a file system that ignores letter case.

#### Scenario: New letter case

- **WHEN** a person renames `README.md` to `Readme.md` and runs `ardent sync`
- **THEN** `.ardent/cache/files/` holds a directory with the name `Readme.md`, and no directory with the name
  `README.md`
- **AND** the structure file in it has the node path `Readme.md`

### Requirement: File errors

When a sync cannot read a tracked file, cannot parse it, or cannot write its structure file, it SHALL report the file
and the error, SHALL go on with the other files, and the command SHALL exit with status 1. A file that does not parse
SHALL keep the structure file of its last scan without a change.

#### Scenario: Unreadable source file

- **WHEN** `README.md` cannot be read, and `docs/spec.md` can
- **THEN** `ardent sync` reports `README.md`, writes the structure file of `docs/spec.md`, and exits with status 1

#### Scenario: Syntax error in one file

- **WHEN** `src/lib.rs` has a syntax error, and `src/main.rs` has none
- **THEN** `ardent sync` reports `src/lib.rs` with the line and column of the error, writes the structure file of
  `src/main.rs`, and exits with status 1

#### Scenario: Syntax error after a scan

- **WHEN** a sync wrote the structure file of `src/lib.rs`, and a person then adds the half-typed line `fn helper(`
- **THEN** the next sync reports `src/lib.rs`, and its structure file keeps its content byte for byte
- **AND** after the person completes the function, the next sync writes a structure file with the node
  `src/lib.rs#fn helper`

#### Scenario: A component exceeds its execution budget

- **WHEN** a scan of `src/large.rs` traps and the next file uses the same format component
- **THEN** the host SHALL preserve any previous structure and stamp for `src/large.rs`, report the error and exit with
  status 1
- **AND** it SHALL scan the next file in a fresh store and instance with a fresh budget

### Requirement: Warnings

A sync SHALL print a warning to standard error for each enabled format without a plugin, each file that two formats
match, each file path that is not UTF-8, each nested project, and each line of a `.gitignore` or `.git/info/exclude`
file that Ardent cannot parse. Ardent SHALL skip such a line, as git accepts it. Warnings alone SHALL NOT change the
exit status, and SHALL NOT stop the deletion of stale structure files.

#### Scenario: Format without a plugin

- **WHEN** `config.yaml` enables the format `html`, and Ardent has no `html` plugin
- **THEN** `ardent sync` warns that the format `html` has no plugin, tracks no file for it, and exits with status 0

#### Scenario: Ignore rule that Ardent cannot parse

- **WHEN** the project is a subdirectory of a git repository, and the `.gitignore` at the repository root contains the
  line `[z-a]`
- **THEN** `ardent sync` warns about the line, deletes stale structure files, and exits with status 0

### Requirement: Invalid configuration

When `config.yaml` is not valid YAML, has no `schema` or an unknown one, has a key that the schema does not define, has
a pattern that is not valid gitignore syntax, or enables a plugin with an invalid or reserved name, `ardent sync` SHALL
fail with a message that names the file, and SHALL write no file.

#### Scenario: Typo in the configuration

- **WHEN** `config.yaml` has the key `exlude` in place of `exclude`
- **THEN** `ardent sync` exits with a nonzero status and a message that names `config.yaml` and the key `exlude`
- **AND** `.ardent/cache/` does not exist after the run, when it did not exist before

#### Scenario: Invalid pattern

- **WHEN** `config.yaml` has `exclude: ["[z-a]"]`
- **THEN** `ardent sync` exits with a nonzero status and a message that names `config.yaml`
- **AND** `.ardent/cache/` does not exist after the run, when it did not exist before

### Requirement: Source files stay unchanged

A sync SHALL write only inside the project's `.ardent/` directory and the selected trusted compilation cache. It SHALL
follow no symbolic link inside `.ardent/`. When a directory that the sync writes to is a symbolic link, the sync SHALL
report it and exit with status 1. User settings and installed user packages SHALL remain read-only to sync.

#### Scenario: Sync of a project

- **WHEN** a person runs `ardent sync` in a project with Markdown and Rust files
- **THEN** every project file and directory outside `.ardent/` and the selected compilation cache keeps its content

#### Scenario: Symbolic link in the cache

- **WHEN** `.ardent/cache/files` is a symbolic link to a directory outside the project
- **THEN** `ardent sync` reports the link and exits with status 1
- **AND** every file and directory in the linked directory stays as it was

#### Scenario: Rebuild compiled code after clearing the cache

- **WHEN** a reader clears the selected compilation cache and syncs a file that needs scanning
- **THEN** the file has the same outline as a scan of the same source with the same component before the cache was
  cleared
- **AND** both scopes' settings and installed packages retain their contents, and the other compilation cache is
  untouched

### Requirement: Verify packages before file discovery

Sync SHALL verify each enabled, installed package before applying project overrides or using its defaults. It SHALL
check changed manifest or component bytes even when no file matches. It SHALL reuse successful verification for
identical manifest bytes, component bytes and supported interface. A sync that needs neither verification nor a scan
SHALL finish without starting a component runtime.

#### Scenario: Metadata mismatch while other formats are usable

- **WHEN** the installed Rust manifest changes its default pattern to `*.txt`, the component still declares `*.rs`, the
  project has no text files, and a Markdown file changes
- **THEN** sync reports the Rust plugin, retains the existing Rust structures and stamps, updates the Markdown file's
  structure, skips stale-structure deletion and exits with status 1

#### Scenario: All files and packages are current

- **WHEN** a person repeats a successful sync with the same packages, verification records and unchanged files
- **THEN** sync reports zero scanned files, preserves their structures and makes no component calls

### Requirement: Keep authored data on its node through a verified reorder

For an Ardent-initiated reorder, sync SHALL use the verified change of position to keep each affected view entry, tag,
action restriction and reference on its original node. This includes the selected subtree, displaced sibling subtrees
and references from other source files' views, even when an old node path still resolves.

#### Scenario: Exchange two occupied checkbox paths

- **WHEN** two checkboxes have different deadlines and the reader moves the second before the first
- **THEN** after sync and reopening the outline each checkbox retains its deadline and view entry ID, and the immediate
  move result selects the formerly second checkbox

#### Scenario: References and restrictions on displaced descendants

- **WHEN** two sibling subtrees exchange positional paths and another view references a child of the displaced sibling
- **THEN** the inline reference, stored reference and backlink identify the original child at its new path
- **AND** each child's assigned tags and disabled actions still apply to that child

#### Scenario: Identical source text with different saved data

- **WHEN** two byte-identical sibling items with distinct view entries trade places
- **THEN** their view entries follow the reviewed permutation even though their fingerprints and the source bytes cannot
  distinguish them

### Requirement: Recover saved data for a committed reorder

Ardent SHALL preserve the verified correspondence until all affected authored views reflect the committed move. Recovery
SHALL finish pending updates exactly once before ordinary path resolution can attach saved data to a different node. If
recovery encounters conflicting external edits, it SHALL report the affected path and preserve those edits.

#### Scenario: Interrupted between source and view writes

- **WHEN** a process stops after publishing the reordered source and before all affected views are saved
- **THEN** the next sync completes the matching view updates, leaves the source in its committed order, and a second
  sync keeps the same results

#### Scenario: A view changes before recovery

- **WHEN** an external edit to an affected view conflicts with a pending update
- **THEN** sync reports the conflict, preserves the external change and retains enough information to reconcile it

### Requirement: Follow a verified subtree across parents and files

Sync SHALL refresh every affected file together and use the verified mapping for the moved node, descendants and
displaced nodes. Each view entry SHALL follow its anchor into the owning source file’s view with its identity, tags,
properties and action restrictions intact. Incoming and outgoing references, including project references, SHALL retain
their targets. Backlinks SHALL reflect the resulting paths.

#### Scenario: An old node path still resolves

- **GIVEN** two numbered siblings have identical text, distinct deadlines and incoming references from another file
- **WHEN** the first subtree moves across files and the second takes its old path
- **THEN** after reopening, each node and its descendants retain their own saved entries and restrictions
- **AND** the moved entries occur only in the destination views and each backlink identifies the correct origin

#### Scenario: Resume an interrupted view transfer

- **WHEN** all source replacements have committed but only some view updates have reached disk
- **THEN** sync completes the matching authored updates once before ordinary path resolution can rebind the entries
- **AND** a conflicting view edit is preserved and reported with its path and sufficient evidence to resume

### Requirement: Distinguish a committed move from a failed refresh

After all approved source replacements commit, Ardent SHALL report a subsequent sync failure as a committed move with a
refresh error. Retrying sync SHALL leave the committed source unchanged.

#### Scenario: Retry after a refresh error

- **WHEN** the destination and all callers have reached disk but refresh fails
- **THEN** the caller learns that the move landed and can retry sync
- **AND** a successful retry refreshes the affected outlines without repeating insertion, removal or caller edits

### Requirement: Report external invariant violations without changing values

Sync SHALL report each violated invariant on externally changed data with its qualified rule, affected entity and
message. A violation alone SHALL be a warning. Sync SHALL preserve the user's values, keep the affected entity available
for a corrective edit and leave unrelated valid edits available. Sync SHALL NOT treat an unmet action precondition as a
data violation.

#### Scenario: Repair one of two invalid tasks

- **GIVEN** an external edit leaves two active tasks with counts equal to their frequencies
- **WHEN** the reader runs `ardent sync`
- **THEN** it warns about both node paths, exits successfully and preserves both values
- **WHEN** the reader raises one task's frequency above its count and syncs again
- **THEN** that edit succeeds and only the other warning remains

#### Scenario: Delete an invalid task when another task inherits its node path

- **GIVEN** two unchecked tasks violate a rule that reads only their checked state
- **WHEN** the reader deletes the first task and the second takes its node path
- **THEN** the deletion succeeds and sync still reports the surviving task's violation

#### Scenario: Reuse diagnostics only while inputs match

- **WHEN** the reader repeats sync with unchanged inputs
- **THEN** the same warnings appear without rescanning the sources or starting a component for an unchanged check
- **WHEN** a provider value, tag assignment, rule or stored field changes without a source edit
- **THEN** the next sync reports only the violations that still apply, including on nodes without local tag entries

#### Scenario: A task is waiting for its period

- **WHEN** all invariants pass and only the date precondition on `@task.markDone` fails
- **THEN** sync reports no violation and leaves the task unchanged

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

### Requirement: Report static formula errors during sync

`ardent sync` SHALL report static errors in project, enabled plugin and node-local declarations on standard error and
exit with status 1. It SHALL identify the affected owner, property or rule, expression location and cause. An invalid
calculation SHALL preserve authored data and remain accessible for repair even when required. A previous successful
check SHALL NOT hide an error after the declaration, its environment or the checker changes.

#### Scenario: Report independent declaration errors together

- **GIVEN** a project tag has two invalid invariants, an invalid precondition and an invalid property formula
- **WHEN** a reader runs `ardent sync` twice
- **THEN** each run identifies all four declarations once and exits with status 1
- **AND** if a node also declares an invalid formula, sync identifies that error in the same run and preserves the
  authored view and project configuration

#### Scenario: An unused tag declares an invalid optional property

- **GIVEN** no node carries `#issue` and its optional Integer property `issue.count` has the formula `node.name`
- **WHEN** a reader runs `ardent sync` twice
- **THEN** both runs report the String result for `issue.count`, exit with status 1 and leave the configuration intact
- **WHEN** the reader corrects the formula and runs sync again with no other errors
- **THEN** sync exits successfully and no longer reports the type error

#### Scenario: Check an optional formula stored on a node

- **GIVEN** two view entries have the same base and assigned tags but different node-local declarations
- **AND** only the second declaration has a type error and neither entry lists any requirements
- **WHEN** a reader runs `ardent sync`
- **THEN** sync identifies the second node and declaration and preserves the authored view bytes

#### Scenario: An earlier check used a different environment

- **GIVEN** a previous sync accepted a formula and the source files and formula text have not changed
- **WHEN** the supplying plugin changes its return type or a newer checker detects a known type error
- **THEN** sync reports the same error and failure status as a run without cached diagnostics

#### Scenario: Distinguish invalid declarations from data violations

- **WHEN** a valid invariant evaluates to false after an external value edit and no declaration or file has an error
- **THEN** sync reports the violation as a warning and exits successfully
- **WHEN** an external edit instead gives that rule a statically non-Boolean expression
- **THEN** sync reports a declaration error and exits with status 1

#### Scenario: An optional formula fails on new data

- **GIVEN** a dynamic predicate succeeds with no children
- **WHEN** a child makes the predicate fail during evaluation
- **THEN** sync reports the receiver, property and cause and a repeated sync retains the warning
- **AND** removing the child or repairing the expression clears the warning after reevaluation
