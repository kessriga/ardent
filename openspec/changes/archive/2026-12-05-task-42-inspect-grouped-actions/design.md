# Design

## Context

The format interface in `wit/format.wit` already reports each grant's owner and property or child type. In
`ardent-core`, `TagDefinitions` resolves inherited declarations. The instance inspector in `ardent-tui` adds local
restrictions and plugin offers, but discards disabled descendant offers. The action list reduces offers to display
strings and a deletion flag. In `ardent-cli`, hosted discovery builds a separate JSON signature for every offer. Backlog
decision-12 requires the reader and agent to use the same host operations and checks.

## Goals / Non-Goals

Use one identity for a choice from discovery through selection and permission checking. Keep terminal navigation in
`ardent-tui`, plugin loading in `ardent-format`, and tag resolution independent of both in `ardent-core`. The
`edit-action` tag property still selects the primary edit for `e`, including a receiver's `set-property receiver-form`
and a body's `set-contents`. Deletion keeps its existing confirmation.

## Decisions

### Build the lists from the grants

Expose the allowed lists as action-specific properties in core tag metadata. Resolve inherited and assigned grants by
verb and qualified declaration, collecting distinct declaring tags for each choice. Use the existing Rust and Markdown
package declarations as the source. A Markdown heading's `level` field, for example, is not itself a grant to rewrite a
heading. Copying the full effective lists into every derived tag would lose the distinction between a local declaration
and an inherited grant.

### Carry the concrete choice through discovery

Use the core action data to carry the qualified declaration, invocation spelling, node path, ordered signature,
constraints, granting tags and availability. Within a group, identify an instance choice by its declaration **and**
target node path. A function may expose the same property on two descendants. Use the inspected revision and existing
per-instance restrictions when joining declarations to plugin offers, retaining disabled choices for inspection. Only
plugin offers supply concrete edit support or format-specific argument constraints. Keep the existing qualified
restriction keys and legacy aliases so reopening a project preserves the reader's choices.

The CLI host can project this result into the agent's structured lists while preserving the existing plan and direct
command arguments. Execution resolves the exact choice again against the reviewed revision. Group membership alone
cannot authorize a write.

### Navigate by the selected row

Give action rows an inspection target in the TUI's existing property viewer. Keep the invoking row and fold state on its
inspection stack. Entries in `allowed-properties` carry property references and entries in `allowed-types` carry tag
references. Reuse the declaration viewers for both. The per-choice `enabled` control still addresses the same qualified
grant on the same node.

In the action list, distinguish the group row from its selectable choices. Pass the selected choice to the existing
property editor or creation draft, including its target and revision. Starting a create draft with a selected type must
preserve the selected type even when other types are available. Parsing a display label would lose that identity when
two choices have the same visible name.

## Risks / Trade-offs

- The active `task-36-inherit-action-declarations` change modifies some of the same requirements. Compare both deltas
  with the current specs before archiving TASK-42. Preserve task 36's contributor sections, inherited grants and
  disabled-action behavior when applying the grouped wording.
- An unsupported choice can lack a live signature. Show the declaration and known arguments, identify it as disabled,
  and omit constraints the plugin did not supply. Test local restrictions separately from lack of plugin support.
- A declaration may be visible through several contributor sections. Deduplicate within each effective list while
  retaining all declaring tags. Test the tag catalog and an instance with an additional granting tag.

## Migration Plan

Derive the grouped lists when reading existing grants. No rewrite of project YAML, view entries or installed package
metadata is required. Test a pre-existing project grant and a saved restriction after reopening. Update hosted discovery
and its plan consumer together, and keep property-first and child-type-first requests valid.
