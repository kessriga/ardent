# Retain node identity after sibling moves

## ADDED Requirements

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
