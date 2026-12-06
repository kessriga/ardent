# Implementing source action coverage

## Context

The Rust and Markdown guests already support source creation and property edits on the parent types in the coverage
tables. The current implementation describes creation inputs as trailing arguments at the selected parent. That makes a
union's first field name a special argument even though it is the same declared property as the union's own name. The
host already prepares candidate bytes to review later plan steps. This change also uses preview to resolve properties
before the first candidate is complete.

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
shared rule for action selectors. Typed literals use the same declaration format in project configuration. Option-list
authoring, tag-filtered node reference pickers and general query syntax are outside this change. Existing project grants
and restriction keys keep their spelling.

The tag catalog exposes one Boolean, `final`, for extension permissions. Both children and properties are closed to new
declarations when it is true. Setting `tags` on a final definition still supplies values for an existing property. Tag
references and their optional per-site requirements appear together in this property.

### Collect required properties through action preview

Register `#argument` for inputs declared by an action. `@create-node` declares exactly one, the required `child-type`
selector. Its allowed values point directly to tag declarations. Inspecting a reference opens that declaration and
preserves the return position.

Property declarations and declarations applying a tag carry a Boolean `required` flag. Resolve them through the
prospective node's effective tags. A required tag application applies at its declaration site. Include required declared
children and resolve their requirements recursively. A complete node must satisfy every required declaration. Count
supplied, defaulted, intrinsic and derived values. A required value confers no permission to edit it after creation.

Every caller previews the selected action at the target path and source revision once it has the action arguments. The
host checks the effective grant and format offer, then asks the format to describe the prospective structure for this
source location. It resolves required declarations and returns either the outstanding properties or a verified
candidate. Each outstanding entry identifies its draft owner and qualified declaration, with its display order, value
type, description and applicable constraints or allowed values. Owners distinguish two instances of the same property.
They remain meaningful across submissions to the same preview and need no persisted node identity.

The picker and hosted agent submit values against those entries and can repeat preview with a partial response. Validate
supplied owners, declarations and values against the current preview. Reject stale, unknown, duplicate or inapplicable
bindings. Recompute outstanding properties until all requirements are satisfied. A caller needs no action-specific rule
to decide whether more input is necessary. A complete preview prepares and verifies the candidate in memory. Only
execution after confirmation or plan approval can publish it, after rechecking revision, permissions and candidate.
Cancellation discards the draft.

Keep selector-first CLI and plan shorthand for existing commands. Translate its positional values at the boundary into
unambiguous owner and property bindings using the offer's display order. Preserve supported legacy component calls
through an adapter for known bindings. Validate the bindings before passing the values in the order the component
expects. Reject an offer whose inputs cannot be mapped to declarations. Both clients consume the same preview data.

### Resolve creation properties in their source context

The format specs list the expected parent grants. Each guest determines insertion syntax, separators, indentation, line
endings and constraints on source values. Parse each supplied value in full and verify the insertion in its enclosing
syntax. A custom grant cannot provide an insertion point.

Every node requires `root.name`. A function or named Rust field needs a written identifier even when the outline could
display a fallback label. A tuple field gets its name from the format. Both field forms require
`rust.field.declared-type` to parse as one Rust type. Creating a union needs its own name and a first field with its own
name and type. Bind the two names to their respective draft nodes. Apply existing identifier and collision rules in the
appropriate scope. Keep the existing exclusions for functions, associated declarations and foreign declarations.
Represent source inputs such as a const initializer by the applicable property declaration on its actual owner. A
verified insertion can introduce required descendants while adding exactly one direct child to the selected parent.

For Markdown, derive heading depth from the parent, initialize a list's required first item from its text, and default a
checkbox to unchecked. Bind written content, including paragraph or item text, to its owning declaration. Preserve
existing sibling parentage, indentation and quote prefixes. Insert a paragraph before a nested heading if appending it
would select the wrong parent. Suppress the offer when there is no safe location. Creating a heading preserves the level
of every existing heading.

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

### Save required authored fields with their owners

When a prospective node requires a stored project property, preview collects and validates its typed value alongside the
source properties. Rescan identifies the new node to anchor in the per-source `@tags.yaml`. A dependent plan step sees
the staged source and tag view. Approval binds the original tag view's exact bytes or its absence. A hosted plan tracks
the revisions its own approved writes and anchor updates produce. An external change requires a fresh review.

After approval, under the project lock, record the original and approved revisions and the exact new entries in
`.ardent/.pending-create.yaml` before replacing the source. Save the tag view through its usual revision-checked write,
then remove the record. If publication stops, `ardent sync` checks which writes reached disk. It clears an unstarted
operation, completes a missing view write, or recognizes both writes as complete. If either file changed unexpectedly,
keep both files and the record and report the conflict. Retrying recovery preserves the entry's ID and creation time.

### Review dependent steps using previewed bytes

In `ardent-cli/src/agent/plan.rs`, replace `ReviewedNode::created`'s property allowlist with the result of verified
creation. For each affected file, start from the reviewed revision, keep candidate bytes and the resulting outline in
memory, and resolve step-result references against that state. Carry forward changes relevant to later targets in plan
order. Use the same grant, assigned-tag, restriction, property discovery, argument and initialization checks as a real
selection on those bytes. Never obtain a candidate by executing a disk-writing action and rolling it back.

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
