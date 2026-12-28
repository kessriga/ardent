## ADDED Requirements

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
