# Design

## Context

TASK-46 rotates siblings in one file. Its `SiblingPlacement` names a neighbor and its verified path map protects saved
data when numbered paths change. TASK-39 and TASK-41 already provide workspace review, recovery and semantic Rename. In
`ardent-cli`, `workspace_host.rs` currently checks the result against the original file and adjusted declaration range,
computes the revision from that file, and clears approval before refresh. All three assumptions matter for a move.

Decision-12 governs selection, receipt and recovery. TASK-38 changes its Rust caller example. Decisions 1, 2 and 4
govern node identity, sync and ownership of view files. Decisions 6 and 8 govern attached syntax and the format
component boundary.

## Goals / Non-Goals

- Give the outline and hosted agent one checked path from discovery to the resulting node. Keep source and authored data
  recoverable across every interruption.
- Let a format supply its own rules without giving a guest direct access to projects, server processes or writes.
- Preserve the existing sibling and Rename contracts, including single-file behavior. Reparenting requires a project. No
  file or directory rename is involved.

## Decisions

### Describe the destination separately from the sibling

In `ardent-core`, extend the action selection model with a destination parent choice distinct from `SiblingPlacement`.
Keep `move-node before|after <sibling>` intact. Propose `move-node into <parent>` for structural moves and a required
`destination` node path for semantic actions. A second interpretation of `before` would weaken the existing sibling
checks.

Declare the permitted incoming node types on the destination owner, through an inherited list of types on
`#system.node`. Format and project declarations supply the values. Resolve base, transitive tags and current
restrictions on both selections, including a file root. Creating a child grants no receipt. For the current parent show
existing sibling placements. Only changing parent requires receipt. Insert at the receiving format’s child insertion
point.

In `ardent-cli`, enumerate tracked parents from the projected project, filter by format, grants and provider
eligibility, and re-resolve both endpoints on direct invocation. Perform expensive semantic work on demand and support
cancellation. Keep `ardent-tui` responsible for choosing, reviewing and revealing results. Use the existing command
menu, Actions review and hosted plan. Release project locks during interaction. A later plan step sees the projected
path, revision and references.

### Give the host and the plugin separate responsibilities

Extend the optional format component interface under `wit/` and verify it in `ardent-format`. Each package advertises
structural support, semantic support or both by eligible selection. Old packages keep their current exports. A
structural provider identifies the selected extent, receiving boundary and separators. The Markdown guest uses parsed
sections and block boundaries. Reject a result that absorbs an adjacent section or requires rewriting unrelated text.

Declare `>lsp.move` in `guests/shared/lsp-commands.yaml`. The Rust package contributes `>rust.move` through its
provider’s `⁘system.root.commands` and grants `@rust.move` on eligible declarations. Use the workspace operation under
the action, separate from the command. A command reference cannot grant a write. Require source movement permission,
semantic action permission and receipt. Rust supplies no structural bypass for reparenting.

Generalize the Rename-only registration and capability checks in `ardent-cli` by declared operation. Keep server
selection, document versions, position encoding, snapshot access and cancellation in the host. Let the guest request
bounded facts such as definitions and references at source ranges through the host. Return typed locations against that
snapshot. The guest supplies proposed replacements or conflicts. Accept no arbitrary server command or unverified path.
A test provider with different access rules must use this interface without a language switch in the host.

### Resolve both directions before changing Rust source

The [rust-analyzer Move Item extension](https://rust-analyzer.github.io/book/contributing/lsp-extensions.html#move-item)
only moves up or down. Treat Move as an Ardent command. The Rust guest combines syntax with server answers to prepare an
edit. A server action title or a text search cannot establish binding identity.

1. Establish the crate and module for both selections from project and resolver inputs, including module declarations.
   Directory names alone cannot establish membership. Reject ambiguous ownership, incompatible destinations, unresolved
   name collisions and unsupported kinds. A file-backed module has one insertion site in its defining file.
2. Resolve uses of the selected declaration and its affected descendants before removal. Include existing imports,
   qualified uses, re-exports and inherent and trait implementations. Resolve outgoing dependencies in signatures,
   attributes and bodies, including relative paths and traits that enable method calls. Track uses by declaration and
   range. Leave unrelated same-named items alone.
3. Build the new paths and repair imports. Keep `impl` blocks and dependencies at their original locations. Preserve
   sufficient existing access, translating relative restrictions as needed. Check visibility along the entire path. When
   widening is necessary, choose the narrowest legal scope covering all required uses. Bind each field or dependency
   change to its owner’s visibility edit grant. Reject an inaccessible path that would require unrelated changes. Show
   old and new access and a motivating use. Warn about a public path change without synthesizing a compatibility export.
4. Rescan the candidate files and query the projected documents. Compare each use with its expected declaration through
   the verified old-to-new mapping, including affected names at the destination. Reject lost, ambiguous or captured
   bindings. If macros, conditional compilation or incomplete server answers prevent verification, report the specific
   uncertainty and preserve the original files. Discard projected documents on cancellation or completion.

### Verify Rust moves in a bundled worker

A reference query cannot name every field copied by a struct update. A compiler can accept a call that silently switches
to a different function. Check identity and access in both snapshots with the rust-analyzer libraries in
`ardent-rust-move`. Keep the stock language server for workspace references and the guest for repair proposals. Use
compiler fixtures in tests to check the engine’s conclusions without compiling projects during interaction.

The host starts its own executable in worker mode on the first Rust verification. Only the Rust Move command uses this
worker. Neither a project nor a guest can select worker code or arguments. Pass the reviewed files and the selected name
range over bounded private pipes. Include the name range of each declaration whose visibility the host has approved for
repair. Build the crate graph from those files in memory. Do not execute Cargo, build scripts or procedural macros.
Reuse the database across requests, replacing changed source text and rebuilding the graph when manifests or file
membership change. Stop the worker on cancellation, communication failure, timeout or session retirement. A failed
request blocks the move. A later request can start a fresh worker.

The Rust guest and worker share Cargo target discovery in `ardent-rust-project`. Resolve relative paths inside the
reviewed project before checking target ownership. Use each target’s edition override or the package edition, including
editions inherited from a workspace. Apply the package edition’s discovery rules. Track examples, integration tests,
benchmarks and build scripts as additional owners. A file that serves as both a library module and a build script could
lose its entry point if the guest treated it as an ordinary module. The host chooses the Rust sources and Cargo
manifests independently of the package’s file patterns.

Read both array forms for Cargo targets, including `[[bin]]` and `bin = [{...}]`. Treat manifests as read-only inputs.
Connect each package’s binaries, examples, integration tests and benchmarks to its library. Resolve reviewed path
dependencies by their crate names, including renamed dependencies and paths inherited from the workspace. Resolve a
workspace path from the workspace root. Link build scripts through their build dependencies.

Give each ordinary build and test build its own source root in the worker’s database. Enable `cfg(test)` and add
development dependencies for unit tests. Both builds link to ordinary libraries. This lets a test helper depend on the
library it tests. Keep evidence for the two builds separate through comparison and approval. A test-only use cannot keep
an import alive in an ordinary build.

Include a local Cargo patch that could satisfy a version dependency. Resolve the patch from the workspace root and honor
package aliases. The worker cannot determine which version Cargo would choose from manifests alone. It can therefore
check an extra consumer or reject an ambiguous patch. It never writes a manifest.

Check the declaring target and its affected local consumers before comparing bindings. The worker does not enumerate
feature or platform combinations. Check the reviewed sources of inactive branches for possible references and glob
imports. Keep stricter checks where a field or inferred type can lose access without any explicit reference. Report
incomplete evidence when the worker cannot rule out an effect. Limit the guest’s refusal of path overrides to the crates
it needs for the move. Check the ownership of edited files across targets in the worker.

The Rust guest proposes path, import and visibility edits. The worker uses rust-analyzer to resolve declarations, field
identities, expression types and signatures. A function value can expose a private parameter or result type before
anyone calls it. Inspect the signature as well as the inferred type, including the trait behind a trait object. Check
expressions inside the moved declaration and uses of the moved type elsewhere in the crate.

Resolve a dependency’s type in the worker. The guest cannot tell from the spelling of an alias whether a caller can use
the underlying type. Check the resolved signature of a function or method and the types of aliases, constants, statics
and fields. For an argument such as `&[]`, rust-analyzer may know the parameter type even when it cannot infer the
element type from the literal alone. Use the resolved parameter in that case. Stop if the type remains unknown.

For each type and field, record the outermost module that has access in the original snapshot. Pass those module paths
to the projected check. Compare paths across snapshots because the analysis database can assign different identifiers
after a move. Check implicit uses in modules that lose access. Skip that check in siblings that never had access. In an
affected module, stop if a macro, conditional compilation, missing source or unresolved use prevents verification. The
worker cannot establish what an inactive branch would do in another build configuration.

Compare the owning crate, caller sites and dependency uses with their definitions through the host’s reviewed byte
mapping. Keep the comparison in the Rust engine. The host supplies the mapping and transports the evidence. Reject
missing or additional sites, changed targets and inaccessible uses.

Compare the references to each declaration whose visibility changes. Exclude only the exact import names that the host
approved for removal. For example, a newly visible inherent method can take precedence over a trait method at an
untouched call site. For each glob import, compare which of the moved or widened declarations the importing module can
see through the glob. Reject gains and losses because a gain can make another call ambiguous and a loss can leave an
unused import. Check public declarations in dependent targets as well. Locate candidate stars in the source, then verify
the import syntax and resolve the imported module in each snapshot.

Use the changed file revisions to limit the cost of checking local bindings and imports. Compare static names visible to
pattern bindings in both snapshots. The reference index can treat a parameter as a local even when Rust forbids it from
shadowing a static. Compare the uses of module and trait imports by scope and resolved declaration. A trait method can
use a trait imported as `_`. Reject a newly unused import unless the host approved its removal. An existing unused
import alone does not block the move.

Resolve struct constructions through aliases and `Self` to check implicit field access. The worker supplies evidence
only. Keep the existing checks on grants, projected server replies and interrupted writes.

### Authorize one relocation and its necessary repairs

Reuse the workspace resolver and provider in `ardent-cli`. Resolve permitted ranges independently of the proposed
replacements. Check each range, original bytes, proposed text, action scope, write policy and required grants. Derive
the permitted move from the subtree and insertion boundaries. Bound repairs to verified uses, necessary imports and
authorized visibility ranges. Reject omissions as well as additions. Keep view writes under host control. A delete
followed by a create would lose identity and could publish half the move.

For a move, verify the result in the receiving outline at the insertion site, with its expected type, descendants and
exact parent. Check removal and all surviving nodes in both outlines. For a common file, apply nonoverlapping edits
against one original snapshot and scan one result. Preserve the existing same-file check for Rename. Compute the
returned revision from the destination and its saved identity. A workspace resource move renames a file or directory and
cannot represent a subtree transfer.

Bind approval to the original and projected selections, providers, grants, relevant source and view revisions, resolver
inputs, warnings, semantic evidence and exact replacements. Keep a digest of the server answers and worker evidence in
the private approval. Order reference locations by file and range so a reordered reply preserves approval. Under the
project lock, verify the whole request again before the first write. A changed caller set, permission or destination
requires fresh review. Keep existing conflict checks at each publication boundary.

### Recover source and authored data in order

Use the existing workspace approval and private per-user verification data. Before publication, bind the original and
intended states of every file, verified path correspondence and affected authored data revisions to the approval. Keep
the existing project record path and schema. Store any additional move evidence with the private approval, bound to its
digest and durable before activation. Avoid a second competing source journal. Preserve the recovery path for existing
approvals.

1. Publish under the project lock with progress checkpoints. On restart block new edits and normal sync until recovery
   classifies every file. Reconstruct the approved input for semantic checks from the recorded originals, even when some
   files already changed. Finish only verified, still-pending writes. Preserve external edits and the record on
   conflict.
2. Once source publication finishes, retain evidence for authored data until it is safe to resume without replaying
   source. Extend the path mapping used by `sync/views/reorder` and the view transfer logic in `sync/views/files`. Move
   entries to the destination’s view file, remap descendants and displaced nodes, and update incoming references in
   other views and project settings. Check the original or expected state for each authored write. Never reassign
   entries solely because an old node path still exists.
3. Refresh all affected outlines and rebuild backlinks. Select or return the moved node. Report a committed move
   separately from refresh failures. Retry pending view updates or sync without replaying the source action. Keep the
   evidence needed for recovery outside the rebuildable cache.

## Risks / Trade-offs

- The worker adds a second index and increases the binary size. Its source-only graph cannot establish every binding
  involving external crates, generated code or the standard library. Reject moves that require unresolved evidence.
- Partial LSP coverage → reject unresolved moves and explain the missing evidence. Sibling placement remains available.
- Large projects → filter candidate parents before requesting semantic checks. Cancel stale work on selection changes.
- External consumers → warn about changed public paths. Ardent can verify only the project it can resolve.
- Concurrent writes → external readers can observe intermediate files. Preserve conflicting saves and identify completed
  and pending writes. Separate file replacements cannot provide simultaneous visibility.

## Migration Plan

Ship optional host support and verified guest packages together. Document `ardent update` for older installations.
Exercise old packages and interrupted Rename and sibling operations before enabling Move. Before downgrading, finish or
reconcile pending edits with the approving version. Keep authored data and existing package settings intact. If
implementation requires changing the specified `.ardent/` format, obtain approval before making that change.
