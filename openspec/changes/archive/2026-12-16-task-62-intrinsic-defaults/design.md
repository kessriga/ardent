# Design

## Context

`PropertyDefinition::reset_value` couples a request for a default to permission to clear a property. It rejects required
properties, hardcodes `system.root.show-when-empty` and returns text for the writer to save. The browser chooses between
`ResetValue` and `UnsetValue` based on that text. A required property needs a default precisely when this reset path is
unavailable.

The existing creation preview treats `DraftProperty.default_value` as supplied input. Putting intrinsic defaults there
would silently satisfy missing inputs, including a required Integer whose current preview asks the reader for a value.
The [proposal](proposal.md) separates these operations.

## Goals / Non-Goals

- Give callers a side-effect-free way to request a validated default. Keep ordinary value lookup independent.
- Preserve the existing authority of the source file, project configuration and anchored view entries under Backlog
  decisions 1, 2 and 4.
- Keep the existing rules for named child defaults, list initialization during declaration, action arguments and
  composite fields. Leave creation prompts, bulk application and restoring inheritance to TASK-61 and TASK-63.

## Decisions

### Resolve defaults only on request

In `ardent-core`, put the built-in mapping on `ValueType` and carry the provider's fixed choice in the existing type
catalog. Keep it outside editable tag fields. Give `MemberDefinition` and the resolved `PropertyDefinition` an optional
typed `DeclarationValue` for the property's own default. Use the same declaration mechanism for built-in exceptions such
as the true default of `⁘system.root.show-when-empty`. Keep the Boolean intrinsic default false.

Let the catalog return a typed value, absence or a validation error identifying the property. Select the explicit
default first. Apply the configured bounds, membership, list and required checks to the candidate. A type may supply
absence even when a particular use requires a value. In that case report the missing value. Keep the existing rules for
required empty Strings and Lists. Never use an empty string as a sentinel for absence.

`ardent-cli` supplies live target and provider validation through the same checks as ordinary edits. Keep `ardent-core`
independent of the terminal and Wasmtime. Do not feed this resolver into ordinary prototype lookup, sync, or creation's
supplied inputs. In particular a named child's inherited priority still counts as a value.

### Add a compatible value provider export

Add an optional `defaults` interface alongside `provider` in `wit/value/value.wit`, following the separate commands
export. It returns one entry per local type name with optional canonical text. An absent option explicitly declares
absence. An empty string is text and goes through validation. Changing the existing `provider.describe` record would
break installed components.

In `ardent-format`, discover the export at provider load, check exact type coverage and validate each present value
through the existing bounded parser, including canonical text and required fields. Keep the result with the loaded type
metadata. Only a missing export selects the legacy rule of absence for every type. A malformed export fails that
provider. `ardent-cli` passes the validated choices into the catalog when registering types. The datetime guest declares
absence explicitly. A test provider exercises a concrete default.

### Keep declaration defaults separate from fields

Propose a schema 1 `default` key inside the detailed member mapping for project tags, tag extensions and node-local
properties. For example, `priority: {type: integer, default: 5}` sets a candidate for future use. Storing 5 under
`fields` instead would immediately supply an inheritable value. Keep shorthand valid when the key is absent. Preserve
explicit zero, false, empty text and empty sequences. Use the existing typed value grammar and reject untyped null.
Removing the key restores the intrinsic choice.

In `ardent-tui`, expose the explicit default in the declaration Inspector using the property's editor. Reuse declaration
ownership and save checks in `ardent-cli`. Validate the candidate declaration as a whole, including edits to type,
bounds, target restrictions and choices. Recheck under the project lock. Track Reference defaults with existing
declaration references on rename, move and recovery. Preserve literal markers in fixed Strings. A stale or invalid
declaration edit must leave the previous declaration and its uses intact.

### Clear through the owning writer

Route `x` through the existing unset operation in `ardent-tui` and `ardent-cli`. Remove reset branches that turn a clear
into a typed write. Recheck the selected owner, revision, value, edit grant and optional status before saving. An
ordinary edit of `0`, `false`, `""` or `[]` still takes ownership of that value.

For inheritable stored values, remove the field and retain local absence with `owned-empty`. A later explicit edit
removes the marker. For a view plugin, clear the supplying entry through its existing binding. For a source property,
require the format's verified removal operation. Writing false to a checkbox would change its state without removing the
property. Keep existing writer-specific rules for clearing declaration settings and named child overrides, including the
no-selection encoding for named child References. Visibility can still fall back to true for rendering without writing
true on the entity.

## Risks / Trade-offs

- A default could hide a missing required value. Keep the existing creation preview test for an outstanding priority and
  test default lookup independently.
- Older binaries reject unknown declaration keys. Require maintainer approval for the schema addition before
  implementation. Readers sharing a project should upgrade before saving explicit defaults.
- Old resets and deliberate entries can have identical stored values. Preserve both. Only future clears change.

## Migration Plan

Ship the compatible host and rebuilt datetime package together. No automatic rewrite is needed. Older providers continue
to load. Before rolling back to a reader that predates `default`, back up the project and remove the new declaration
keys with the newer reader. Preserve instance fields and local absence markers.
