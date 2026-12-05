# Concrete action choices

## ADDED Requirements

### Requirement: Resolve the same creation and property choices for both callers

For the same node path and revision the picker and hosted agent SHALL expose the same concrete choices, grant sources,
availability, argument order, descriptions, value types, required flags and applicable constraints. Child creation SHALL
require an effective grant on the parent tag or an assigned tag and a format offer at the insertion point. Execution
SHALL recheck selector membership, restrictions, argument count and values before publishing.

#### Scenario: Select a child type before entering values

- **WHEN** a caller chooses a named field on a struct with a written braced field list
- **THEN** the complete invocation takes `rust.field`, the name and the declared type, in that order
- **AND** choosing the tag reference supplies the selector once and asks only for the two trailing arguments from the
  parent-specific signature

#### Scenario: A grant has no executable offer

- **WHEN** a tag grants a child type but the selected parent has no supported insertion point, or the reader has
  disabled creation of that type there
- **THEN** inspection can explain the grant and its availability, the picker cannot submit it, and a caller supplying
  the tag directly receives a rejection with the source intact

#### Scenario: Restrict a new source action

- **WHEN** an action is disabled on the selected node after discovery, or an edit is submitted against stale source
- **THEN** direct execution and the approved agent step both reject that request and preserve the current source bytes

### Requirement: Verify the structural effect of a create or property edit

Before publishing, the host SHALL rescan candidate bytes, verify the requested direct child or property value, and
preserve the unrelated outline and bytes. After success it SHALL return the resulting node path and revision for later
edits.

#### Scenario: An insertion absorbs existing Markdown content

- **WHEN** a proposed insertion introduces the requested heading but moves an existing sibling beneath it
- **THEN** the host rejects it before writing the file

#### Scenario: A plugin changes more than a checkbox marker

- **WHEN** a checkbox replacement produces the requested Boolean but also replaces part of the item's text
- **THEN** the host rejects the replacement and the original bytes stay intact
