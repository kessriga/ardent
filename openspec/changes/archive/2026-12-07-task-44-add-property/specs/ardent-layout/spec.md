## MODIFIED Requirements

### Requirement: Locate tag definitions and assignments

Project `config.yaml` SHALL accept an optional `tag-definitions` mapping. Ardent SHALL read per-node custom tag
assignments, node-owned declarations and their values from `.ardent/views/<source path>/@tags.yaml`, using the stored
view entry and anchor rules. These records SHALL belong to the project and survive a cache rebuild. Projects without
either addition SHALL continue to open.

#### Scenario: Rebuild the example cache

- **WHEN** a reader removes the example project's cache, syncs and opens the second checkbox in `notes.md`
- **THEN** its two additional tags and its stored priorities reappear from project config and
  `.ardent/views/notes.md/@tags.yaml`
- **AND** the existing deadline remains available from its own view entry

#### Scenario: Move a tagged node

- **WHEN** sync resolves an existing tag entry's anchor in another source file
- **THEN** the entry follows the node under the new source path with its tags, declarations and values intact
- **AND** an unresolved anchor stays in its last known file and contributes to no other node

#### Scenario: An orphan retains a local declaration for recovery

- **WHEN** a node with a locally declared `review-note` and a saved value disappears and sync leaves its anchor orphaned
- **THEN** the view entry retains its ID, declaration and value and supplies no property to a sibling
- **AND** when the anchor is confirmed on the recovered node, the same declaration and value appear there

#### Scenario: Rename a node with an empty property

- **WHEN** sync reattaches the anchored entry to a renamed function before the reader has set its local property's value
- **THEN** the renamed function still shows that empty declaration after a cache rebuild and reopen
