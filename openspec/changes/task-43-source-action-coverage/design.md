# Implementing source action coverage

## Context

The Rust guest already finds named and tuple field types in `guests/rust/src/properties.rs`. Its property edit discovery
in `property_actions.rs` offers that range only for parameters. The Markdown guest reads checkbox state but exports no
creation or property edit signatures. In `ardent-cli`, the plan reviewer predicts follow-up edits from a short list for
`rust.fn`. Those predictions cannot distinguish a tuple field from a named field.

Decisions 5 and 8 assign heading nesting and syntax recognition to the format plugin. Decision 12 gives the host sole
authority to write source. The Rust and Markdown spec deltas contain the proposed coverage tables. A child tag in a
table grants permission. The concrete parent, revision, format and local restrictions determine availability.

## Goals and boundaries

Use the same qualified choice for inspection, argument entry, plan review and execution. Preserve the existing CLI
syntax, project tag declarations, per-node restrictions and approval workflow. No project data migration is needed.
Creating a node may insert its delimiters and required syntax. Rewriting existing nodes to make room, promoting Markdown
sections, or repairing references falls outside the operation.

## Decisions

### Keep the value type and its allowed values on the declaration

In `ardent-core`, give `#property` and `#argument` the same optional `allowed-values` rule. The value type describes one
selected value. An omitted rule leaves it subject to its value type and ordinary validation. A rule resolving to an
empty set offers no valid value. A literal keeps its declared type, and a reference keeps the identity of the
declaration it points to. There is no `#value` tag to register or new identity to persist.

Both action selectors are required instances of `#argument`. The value type of `child-type` is Tag. The value type of
`property` is a property declaration reference. Derive their allowed values from effective create or set grants on the
target. Preserve the identity of the granting tags, including when several grant the same value. Resolve plugin support
and per-node restrictions at the reviewed revision. The inspector can explain an unavailable grant while the picker and
execution accept only enabled choices. When several descendants offer the same property, keep each node path with its
offer so selecting one cannot edit another.

For a property whose permitted strings are `todo` and `done`, each value would be an ordinary string. TASK-43 uses the
shared rule for action selectors. Project-configurable option lists, tag-filtered node reference pickers and a general
query syntax are outside this change. Existing project grants and restriction keys keep their spelling.

### Resolve input signatures on the selected parent

Register `#argument` alongside `#action` and `#property`. An argument inherits name and description and declares its
required flag and value type. Read ordered trailing inputs from the signature for the parent, revision and selected
child type. Two parents can allow the very same `#rust.field` tag while supplying different signatures. Store argument
descriptions and constraints with the signature. In `ardent-format`, use optional versioned descriptive metadata. Older
components retain text inputs, their required flags and any existing constraints.

In `ardent-tui`, inspecting an argument opens its properties. Following a tag or property reference under its allowed
values opens the existing declaration and preserves the return position. Choosing an enabled child type in the action
picker re-fetches its contextual signature and opens the inline form. It displays trailing inputs in order with their
descriptions. The allowed-value row itself owns no arguments.

In `ardent-cli`, migrate hosted discovery and the agent instructions together. Publish typed references on the
selector's `allowed-values`, and report target, grant sources, availability and contextual signatures with the
corresponding offers. Bind submitted selector-first commands against those offers, including during in-memory review.
Validate the selected value and the trailing arguments again before publication.

### Use explicit grants and format-specific creation signatures

Keep the parent tables in the format specs as the expected coverage for tests. Each guest determines syntax, separators,
indentation, line endings, argument descriptions and validation. Parse and validate the whole argument and check the
insertion in its enclosing syntax. A grant on a custom tag cannot turn an unsupported target into a writable parent.

Rust field creation takes `name, declared-type` in a record field list and `declared-type` in a tuple field list. Both
arguments on a named field are required. The latter string must parse as one Rust type. Reuse the existing identifier
validator and property type reader for creation, discovery and the subsequent write. Apply the appropriate name
collision rule for this parent. Preserve the existing one-name function signature and its exclusions. For other listed
children, require the input needed for valid syntax in that parent. For instance, a type alias requires its assigned
type, and a const definition also requires an initializer. Associated and foreign declarations must use the spelling
their enclosing block permits. One checked insertion can contain the requested child's own descendants, as creating a
function already does with its body. Check that it introduces only one new direct child.

For Markdown, create headings from the parent's depth and text, lists from their first item, and checkboxes from item
text with an initially unchecked marker. Choose a location where existing siblings keep their parent. A paragraph
appended after a nested heading could land under the wrong heading. Choose an earlier insertion point within the
intended section or suppress the offer if no such point exists. Preserve indentation and quote prefixes through nested
containers. A new heading never changes the level of an existing heading.

### Verify property edits and insertions before publishing

Keep byte-level checks in `ardent-cli`. The existing Boolean marker verifier covers insertion or removal of a Rust
keyword. A Markdown checkbox requires a bounded substitution inside its own task marker. Verify the old and proposed
marker spellings, the requested Boolean on rescan, and the surrounding bytes. Preserve an already-correct marker,
including uppercase `X`. Do not accept an arbitrary replacement merely because it rescans to the expected value. Apply
equivalent checks to a Rust bound delimiter when adding a bound. Keep source property discovery, grants and the write
path keyed to the same declaration.

Factor candidate preparation out of `sync/source_insertion.rs` so an in-memory preview and a real create perform the
same range, parent and result checks. Compare pre-existing nodes across insertion using correspondence by order, type,
byte offsets and parentage. A new sibling can renumber positional paths. Distinguish that from an insertion that absorbs
an old sibling. For an empty tag-defined parent require a format-proven location in written source and unambiguous
correspondence to the resulting parent. Only publication takes the source replacement path and runs sync.

### Review dependent steps using previewed bytes

In `ardent-cli/src/agent/plan.rs`, replace `ReviewedNode::created`'s property allowlist with the result of verified
creation. For each affected file, start from the reviewed revision, keep candidate bytes and the resulting outline in
memory, and resolve step-result references against that state. Carry forward changes relevant to later targets in plan
order. Use the same grant, assigned-tag, restriction, property discovery and argument checks as a real selection on
those bytes. Never obtain a candidate by executing a disk-writing action and rolling it back.

Review rejects an unavailable follow-up before approval. Cancellation discards the previews. Execution prepares each
approved step again, under the existing revision and publication checks, and uses the actual path and revision returned
by the preceding step. A later failure reports the committed prefix. The preview is neither a reservation nor
authorization to publish bytes.

## Risks and verification

- Different source forms share a tag. Exercise the coverage tables with separate fixtures for named and tuple fields,
  bodyless declarations, absent syntax, nested Markdown containers and the file root.
- A parseable insertion can move existing nodes or manufacture extra siblings. Include adversarial guest responses and
  assert unchanged source on refusal.
- Preview adds scans during review. Reuse the current per-file snapshot within a plan and discard it on cancellation or
  completion. Existing source-size and plugin execution limits apply.
- The active TASK-36 change touches some of the same capabilities. At archive time, reconcile the affected requirement
  text against the latest specs and retain its inherited grants and instance restrictions.
