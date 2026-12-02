# source-actions Specification

## Purpose
Let a caller discover the edits a source node permits and submit a complete request without a terminal or a prompt.

## Requirements

### Requirement: Discover and invoke actions without interaction

Ardent SHALL expose discovery and invocation for a target node path without requiring an interactive terminal. Discovery
SHALL identify the permitted verb, child type and ordered argument names required by the format plugin. A create request
SHALL carry the child type first, followed by the arguments for that type. Missing or invalid arguments SHALL return an
error to the caller.

#### Scenario: An agent creates a named function

- **WHEN** a caller lists actions for an inherent Rust impl and submits the advertised `create rust.fn reset` request
  for its node path with standard input closed
- **THEN** the request succeeds without reading input and sync shows a direct child labeled `fn reset`

#### Scenario: An incomplete request cannot start an edit

- **WHEN** a caller submits `create rust.fn` to an eligible node
- **THEN** the request fails with a diagnostic identifying the missing name and the source bytes stay identical

### Requirement: Check the target before committing an insertion

Ardent SHALL check permission, plugin support, parent identity and source revision at execution. It SHALL restrict a
successful write to one insertion in the selected tracked source file. It SHALL reject an invalid insertion, stale
selection or changed permission before writing. Success SHALL preserve all pre-existing source bytes and refresh the
outline through sync.

#### Scenario: The file changes after the reader selects an action

- **WHEN** an external edit changes the selected source before the reader submits the request
- **THEN** Ardent reports a stale selection and preserves the external edit byte for byte

#### Scenario: A caller bypasses discovery

- **WHEN** a caller directly requests creation on a node that does not permit the action
- **THEN** the request fails and leaves the source bytes identical

#### Scenario: The plugin proposes an insertion in the wrong block

- **WHEN** a proposed insertion falls outside the selected parent or the resulting scan puts the new node under a
  sibling
- **THEN** the host rejects the insertion before writing the file
