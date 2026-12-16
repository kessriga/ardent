# Design

## Context

The [proposal](proposal.md) extends the Move workflow from TASK-38. The Rust package limits Move to file and module
parents. The guest rejects moves within one module and repairs callers as paths to module items. The worker rejects
associated items and omits generic parameters and `Self` from its dependency comparison. A function without callers can
therefore lose part of its public contract even if the caller comparison succeeds.

Backlog decision-8 puts the format plugin behind the WebAssembly component boundary. Decision-10 distinguishes repeated
labels by position. Decision-12 gives the outline and agent the same grants and reserves publication, recovery and sync
for the host.

## Goals / Non-Goals

Keep one command, one destination argument and one approval. Verify the enclosing type independently of the current
callers. Keep Rust semantics in the Rust component and its bundled verifier. Leave `ardent-core`, sibling placement, the
terminal interface and the durable workspace format unchanged.

## Decisions

### Select the function and the exact block

In `ardent-rust-component`, extend the package’s Move parent types and declare receipt of `rust.fn` on
`rust.inherent-impl`. Use the parsed owner to select a direct function child with or without a receiver. Keep the
existing module-item path separate. The package lists allowed parents and grants independently, so widening the parent
list alone could also admit an associated constant or a free function as a method.

In the Rust guest’s relocation and semantic move code, pair an inherent function only with another inherent block. Check
the insertion boundary against that block’s body. Compare file and block ranges to exclude the original parent. The
same-module exclusion still applies to module items. Preserve crate ownership, conditional compilation, conflict and
permission checks. Transfer only the scanned function extent, including attached annotations. Never remove the source
block. Use the actual destination node path, such as `src/lib.rs#impl Engine.2`, even when labels repeat.

### Check the enclosing contract before offering a destination

Have `ardent-cli` intersect the guest’s eligible candidates with a batched check by `ardent-rust-move` for inherent
functions. Pass the selected identifier and candidate block locations over the existing private worker connection. Use
one projected workspace for the batch, including earlier agent steps. Reuse this check for a direct request and
recompute the selected pair during approval and recovery. Keep the full caller and dependency review for the chosen
destination. Rebuilding the project for every candidate would make discovery needlessly expensive.

In the worker’s analysis, resolve both inherent implementations in ordinary and test builds. Match the defining type,
then match the applied type arguments structurally to establish a unique one-to-one mapping of enclosing type, lifetime
and const parameters. Respect parameter kinds and repeated occurrences. Ignore optional trailing commas in generic
argument lists. For name conflicts, strip raw prefixes and compare identifiers in Unicode normalization form C (NFC).
Keep the apostrophe that distinguishes lifetimes from type names. Compare resolved bounds and `where` predicates under
that mapping, including implicit constraints. Equivalent inline and `where` bounds must match. Reject specialization,
changes in either direction, capture by a function parameter, incomplete evidence or disagreement between builds. Equal
labels cannot establish identity. Comparing caller sets alone misses changes to unused functions.

When a function repeats a bare prelude trait bound from its implementation, compare the predicate with the enclosing
contract. The worker can verify `where T: Clone` this way only if both blocks share the same module and the bound
applies to the same parameter. It records those use ranges in both snapshots. Other unresolved dependencies still block
the move.

### Authorize each changed parameter use

Add an optional WebAssembly Interface Types (WIT) export alongside semantic Move, following the optional rename exports.
Keep the current repair variants intact for older packages. Bind the export in `ardent-format-guest` and
`ardent-format`. The Rust guest proposes use ranges within the function and the enclosing source and destination
parameter declaration ranges. The host reads the destination spelling from the reviewed declaration. The worker
independently reports the declaration correspondence and resolved uses. It supplies evidence only.

In `ardent-cli`, require an exact match for the changed uses. Reject missing, extra, overlapping or out-of-range
substitutions. A missing export cannot authorize a required substitution. Keep ordinary path repairs subject to their
existing final-identifier check. Text replacement could change a nested item, comment or literal. Treat substitutions as
simultaneous changes on original byte ranges, including uses in the signature, bounds and body.

Keep language server queries inside the selected subtree. When checking projected answers, map an enclosing parameter
definition to its counterpart only for a proven use inside the moved function. The original declaration still exists for
other functions. Apply the same rule to references to the enclosing `Self` when the server identifies the block. Track
both ends of a replaced token so a longer name such as `Item` resolves at its full projected range. Check changed
descendant labels by replaying every authorized edit within the original node’s byte range. One predicate can contain
both a parameter substitution and a qualified trait path. Recovery recomputes these edits from the reviewed inputs.

### Verify calls through the type

For an inherent function, the guest checks caller access without rewriting the call to a module path. The path to
`Engine::reset` stays valid when the implementation changes modules. Suppress the module-item public path warning for
that case. Resolve the moved body’s own dependencies in the destination scope. Use the existing grant checks for any
required path, import or visibility repair.

Extend worker evidence to check the destination owner, `Self`, parameter bindings and field and call targets in both
snapshots. Compare exact caller sets, including qualified calls, recursive calls and calls that might switch between
trait and inherent functions. Include the verified mapping in the semantic review digest. Retain projected language
server checks, rescanning, the single workspace review and the existing result path and revision handling.

## Risks / Trade-offs

- Some equivalent bounds may be hard to prove. Reject uncertain cases with the affected block and reason. Never infer
  equivalence from a shared spelling or a successful build.
- The worker now participates in destination discovery. Respect the existing cancellation and input limits and drop
  stale responses. If verification fails, withhold the affected move and keep unrelated operations available.
- Changing the length of a name shifts later ranges. Test moves in both directions in one file and across files,
  including repeated labels and references outside the selection.

## Migration Plan

Ship the rebuilt Rust package with the host. Older packages keep module moves. No project data migration is needed. To
roll back, resolve pending workspace edits with the matching host before restoring the previous host and package.
