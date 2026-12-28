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

### Requirement: Reproduce a published Markdown heading rename

After a verified heading rename, sync without cached data SHALL reproduce the checked node paths, tag assignments, view
entry identities, effective values, reference targets, backlinks and diagnostics. Execution and recovery SHALL use the
same saved configuration and view replacements. Sync SHALL finish outstanding updates exactly once, preserve conflicting
external edits and never publish a rejected rename.

#### Scenario: Rebuild without cached structures

- **GIVEN** a heading named `Plan` has a stored priority of 3, a tag assignment and a child
- **AND** a view entry on `other.md#Index` references the heading and a project declaration references the child
- **WHEN** Ardent renames the heading to `Design` and the reader rebuilds the cache with `ardent sync`
- **THEN** the same view entry IDs and tag assignment follow the renamed nodes and the priority remains 3
- **AND** the two references use the new node paths and the heading's backlink leads to the original entry
- **AND** the same effective values and diagnostics appear after reopening the project

#### Scenario: A quote disappears and the entry needs an ID

- **GIVEN** a view entry quotes the old heading title and lacks an ID and creation time
- **AND** an unrelated view also lacks entry metadata
- **WHEN** Ardent saves the rename and refreshes the outline
- **THEN** it uses the checked entry with its new ID and creation time, marks the quote unconfirmed and clears its line
  range
- **AND** it leaves the unrelated view unchanged
- **AND** a later sync keeps the same ID, creation time and quote status

#### Scenario: Moving an entry changes which backlink a plugin sees first

- **GIVEN** two view entries reference the same node and a plugin stores the first backlink's summary in two other
  entries
- **AND** a heading rename moves the first entry after the second
- **AND** only one of the entries that store the summary links directly to the heading
- **WHEN** a caller saves the rename directly or with approval
- **THEN** both entries already contain the second entry's summary when the action finishes
- **AND** a preview shows the indirect change before approval
- **AND** the rename leaves an unrelated stale field unchanged
- **AND** a fresh sync without cached structures leaves the moved entry and both updated entries unchanged

#### Scenario: Stored references omit a contributing entry

- **GIVEN** a changed entry reads a backlink list and a contributing entry has missing or orphaned references
- **WHEN** a caller saves a heading rename directly or with approval
- **THEN** the rename rebuilds the contributing references from the fields even when the initial lookup was empty
- **AND** a fresh sync leaves the references, order and stored summary unchanged

#### Scenario: A removed marker leaves a cached reference to the destination

- **GIVEN** a comment no longer links to `notes.md#Design` but its `refs` still names that node path
- **WHEN** a caller renames `notes.md#Plan` to `notes.md#Design`
- **THEN** the preview includes removal of the obsolete reference
- **AND** the comment supplies no backlink to the new heading after publication or a cache rebuild

#### Scenario: A reference repair is independent of the plugin result

- **GIVEN** an entry already stores the heading label and backlink summary that the rename would produce
- **AND** a different field in that entry references a node renamed outside Ardent
- **WHEN** the rename needs no change to the backlink order
- **THEN** the original approval stays valid and the rename leaves the entry and its backlink providers unchanged
- **AND** standalone sync repairs the unrelated reference

#### Scenario: A backlink comes from the wrong view

- **GIVEN** a changed entry reads a summary from a backlink stored in the wrong file
- **WHEN** the rename moves that contributor to its own view and assigns IDs
- **THEN** preview and publication use the final order in the destination
- **AND** a fresh sync preserves both views and the stored summary

#### Scenario: A backlink target changed names outside Ardent

- **GIVEN** another editor renamed a heading in a separate file and a saved reference still uses its old name
- **WHEN** a heading edit reads backlinks to the new name and the fingerprint identifies the same heading
- **THEN** direct and approved execution recover the reference and store the summary from the resulting order
- **AND** rebuilding the cache preserves the reference and summary

#### Scenario: A plugin adds a link while normalizing a field

- **GIVEN** a plugin reads another outline and its updated field now links to a node
- **WHEN** a heading edit reads that node's backlinks
- **THEN** the edit includes the new link, its reference and the resulting summary
- **AND** unrelated field repairs wait for standalone sync
- **AND** a fresh sync preserves the contributing entries and the stored summary

#### Scenario: A second move restores the original backlink order

- **GIVEN** a plugin stores the first backlink's summary in two other entries and one has a stale summary
- **WHEN** a heading rename moves two entries and the second move restores the original first backlink
- **THEN** the preview omits both entries that store the summary and the rename leaves their contents unchanged
- **AND** standalone sync updates the stale summary

#### Scenario: A plugin changes an entry stored under the wrong source file

- **GIVEN** an entry stored under `a.md` belongs to `z.md` and reads the outline of `notes.md` by filename
- **WHEN** renaming a heading in `notes.md` changes the entry's stored fields
- **THEN** the rename moves the entry to `z.md` and uses its destination to determine backlink order
- **AND** a fresh sync preserves both the location and the summaries

#### Scenario: Incoming entries have no IDs

- **GIVEN** several entries without IDs will move into the same view and a plugin stores the first backlink's summary
- **WHEN** a reader repeats the preview and executes the original approval without editing any files
- **THEN** the previews agree and the saved summary matches the approved order
- **AND** a fresh sync preserves that order

#### Scenario: A sibling loses its numbered suffix

- **GIVEN** `notes.md` contains two sibling headings named `Plan`
- **WHEN** Ardent renames `notes.md#Plan.1` to `notes.md#Design` and the reader runs sync again
- **THEN** the former `notes.md#Plan.2` keeps its own stored fields and restrictions at `notes.md#Plan`
- **AND** incoming references to the two sections and their children still identify their original targets

#### Scenario: The source reached disk before the views

- **WHEN** publication stops after replacing the source and the action's time window closes before the next sync
- **THEN** sync finishes the matching view and declaration updates without repeating the source edit
- **AND** a second sync leaves the same entries and references in place
- **WHEN** an external edit instead conflicts with a pending replacement
- **THEN** sync names the file and keeps both the external edit and the recovery record

#### Scenario: A view holds the last fingerprint of a declaration target

- **GIVEN** a stored reference supplies the fingerprint that recovers a declaration target
- **AND** the rename removes that stored reference
- **WHEN** publication stops after any authored write and the reader runs sync without cached data
- **THEN** the declaration points to the same recovered node as in an uninterrupted rename

#### Scenario: Recovery resumes between view writes

- **GIVEN** a rename assigns entry IDs and creation times and moves entries between views
- **WHEN** publication stops after any write and the reader runs sync twice
- **THEN** both runs preserve the planned IDs, creation times, entry order and backlink summaries
- **AND** each moved entry appears once at its destination even when a view both sends and receives entries

#### Scenario: A whole view moves to a new path

- **WHEN** a rename moves all entries from a single view to a new view with no other contributors
- **THEN** the destination retains the original file's access and extended metadata, including after recovery
- **WHEN** either file's permissions or extended metadata change after the copy and the files differ
- **THEN** Ardent names both files, preserves both copies and keeps the receipt for retry

#### Scenario: An interruption leaves the original in private storage

- **GIVEN** Ardent has copied a view and moved the original into private storage
- **WHEN** sync resumes after an interruption, even if the cache was cleared
- **THEN** it restores the original before checking the pending changes
- **AND** if either copy changed, it keeps both copies and the pending plan

#### Scenario: Another editor saves while Ardent removes a view

- **WHEN** an editor saves through the open original during verification
- **THEN** Ardent preserves the edit and reports a conflict
- **WHEN** a new file occupies the original path when Ardent tries to restore the saved copy
- **THEN** Ardent leaves both files intact, reports the saved location and keeps the removal record for retry

#### Scenario: The destination changes during removal

- **WHEN** an editor changes or deletes a destination while sync removes an empty view, including during recovery
- **THEN** sync checks the destination after flushing the verification marker and before deleting the original
- **AND** a missing destination or a revision mismatch preserves the original and the pending move
- **WHEN** a whole view's destination has different permissions at that check
- **THEN** Ardent keeps both files and reports the conflict

#### Scenario: An editor replaces a destination during verification

- **WHEN** an editor replaces a destination or saves it in place after sync reads its bytes but before sync finishes
  checking all destinations
- **THEN** sync rechecks each destination's file identity, size and change time before deleting the original
- **AND** a mismatch preserves the original, the editor's version and the pending move

#### Scenario: A move leaves entries in the source view

- **WHEN** an editor changes the destination while sync verifies the locked source
- **THEN** sync checks the destination after verifying the source and before replacing it
- **AND** a mismatch preserves the source, the editor's version and the receipt
- **WHEN** an editor saves the source while sync reads the destinations
- **THEN** sync detects the changed source before replacement and preserves the edit and the receipt
- **WHEN** the filesystem requires a fallback rename
- **THEN** sync rechecks both sides before that rename without repeating action authorization

#### Scenario: A view changes before sync clears the move receipt

- **WHEN** sync or recovery is about to clear a move receipt, even if recovery needed no write
- **THEN** it rechecks the source and destination against the revisions it used or published, including absence
- **AND** a changed, missing or newly created view preserves the receipt and blocks duplicate ID repair in those views

#### Scenario: Two entries move together and both copies of one entry change

- **WHEN** neither copy matches the recorded entry and the views still share an entry ID
- **THEN** sync reports the two views without assigning the conflict to an unverified ID
- **AND** it can finish the unchanged move regardless of which receipt it reads first

#### Scenario: A pending view entry has conflicting copies

- **WHEN** the two views hold different versions of a moving entry with the same ID
- **THEN** repeated sync reports the conflict and preserves both copies, their ID and the receipt even after cache
  removal
- **AND** sync still repairs unrelated views
- **WHEN** the reader keeps one copy and runs sync again
- **THEN** sync clears the receipt and preserves the remaining entry's ID

#### Scenario: A final check fails

- **WHEN** the last check fails while Ardent holds the original in private storage
- **THEN** Ardent restores the same file with its permissions and contents intact, without writing a replacement
- **AND** if the original path is occupied it retains the private file and record for retry

#### Scenario: A rename moves more whole views than Ardent can open at once

- **WHEN** the system can open enough files for a single move and a rename moves hundreds of whole views
- **THEN** Ardent stages one copy at a time during both the rename and recovery

#### Scenario: A directory flush failed after a move

- **WHEN** sync finds an arrival already in place
- **THEN** it flushes the destination directory before removing the originals
- **WHEN** sync finds the original already removed
- **THEN** it flushes the nearest surviving parent directory before clearing the receipt

#### Scenario: Recovery cannot read or replace a view

- **WHEN** a pending view is inaccessible or no longer a regular file
- **THEN** sync names the affected file and retains the receipt

#### Scenario: A view changes between the last scan and refresh

- **GIVEN** the new node path will make a reference in the view live, with or without a change to the stored entry
- **WHEN** another editor saves the view after the scan but before the last revision check
- **THEN** Ardent preserves the view and stops before writing the source
- **WHEN** the editor saves the view after the source exchange but before refresh
- **THEN** Ardent reports a refresh conflict and preserves both the renamed heading and the editor's view

#### Scenario: Several entries move into an existing view

- **WHEN** sync moves a group of entries from one view into another
- **THEN** the destination has the same order as if sync had inserted each arriving entry by ID
- **AND** an interruption after saving the destination leaves each move recoverable without duplicating or losing an
  entry

#### Scenario: Publication never started

- **WHEN** the action fails its last check after staging and the reader runs sync twice
- **THEN** neither sync applies any part of the rejected rename or reports an outstanding rename to finish
- **WHEN** an interruption leaves a pending heading rename and a reader edits a view while the original source file and
  its contents remain unchanged
- **THEN** sync discards the pending rename and preserves the reader's edit
