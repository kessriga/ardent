# Design

## Context

See the [proposal](proposal.md) for the use case. The Rust scanner already exposes trait members. The Rust guest and
worker reject them for Move. In `ardent-cli`, semantic Move expects one removal and one insertion, limits language
server queries to the selection and checks the rescanned outline against one moved subtree. A workspace edit can already
publish replacements across files.

Backlog decision-8 defines the format plugin boundary. Decision-12 assigns grants, review and publication to the host.
Decisions 1, 2, 4 and 10 govern anchors, sync, per-file views and repeated node labels.

## Goals / Non-Goals

Keep one selection, one destination argument and one result. Require evidence for each related move, including effects
on implementations whose bytes stay the same. Keep Rust semantics in the guest and worker. Keep `ardent-core` free of
Rust-specific rules, terminal code and plugin runtime dependencies. Reuse the workspace approval and recovery format.

## Decisions

### Select the declaration and identify the affected implementations

In `ardent-rust-component`, extend the Rust package’s Move parent types to include traits. Accept direct member
declarations, including signatures without bodies. Declare receipt of the supported member kinds on traits and trait
implementation blocks. Check source and destination syntax as a pair. Only a verified companion move can transfer an
implementation member. Keep independent moves from trait implementations and creation of new members there disabled.

In `ardent-rust-move`, extend the batched destination check to resolve both traits and enumerate implementations over
the projected project, including local consumers. Check ordinary and test builds separately. Match parameters and bounds
uniquely. Compare the implementing type’s arguments separately from the trait’s arguments. Compare resolved identities
even when labels match. Reject uncertain coverage, conflicting names, incompatible substitutions or overlap that
prevents a unique pairing. When checking disabled modules and macros, include aliases that resolve to either trait. A
blanket implementation cannot receive an override for just one of its types. Ask rust-analyzer whether the receiver
types and trait arguments can unify. Count lifetime positions when locating type arguments in a trait reference. Treat
each implementation’s parameters as independent unknowns. This distinguishes `Motor` from `&Motor` while still detecting
a blanket implementation that covers both. When the destination inherits the selected member, exclude that declaration
from the name conflict check. A different inherited member with the same name still blocks the move.

An unresolved trait path can hide a local implementation. Ignore it only when the path names a known external crate,
such as `core` in `::core::convert::From`, and the first segment resolves to no local item or local dependency.

For each source implementation, identify the matching destination and record either an explicit definition or use of the
default. Check remaining destination implementations against the default. Equal implementation sets would exclude the
`Circle: Shape` example. Counting blocks would miss mismatched types. Check what the default refers to in the
destination trait even when every known type overrides it.

Use the same check for discovery and direct requests. In `ardent-cli`, return implementation node paths and effects with
the selected destination to the outline and agent. Keep the destination node path as the only submitted value. Recompute
the set against earlier projected agent steps. Callers cannot supply or omit individual implementations.

### Verify each transfer before expanding the query scope

Add an optional WebAssembly Interface Types (WIT) export for related moves. Bind it in `ardent-format-guest` and
`ardent-format`. Keep the existing single-move interface intact. The Rust guest proposes the declaration and explicit
member ranges, their destination parents and the required repairs. The worker supplies evidence only. In `ardent-cli`,
compare the proposal with the complete verified set. Reject duplicates, omissions, unexpected members and overlaps.
Group explicit definitions by source and destination file so the guest can parse each file once per pair. Require one
transfer per definition in request order. Check each scanned subtree and its insertion boundary independently.

Require the effective `@rust.move` and `@move-node` grants on each moving node and receipt on each parent. Recheck
instance restrictions, project write policy and any separate repair grants. A binding to the same trait cannot grant
permission to move another node. Report the paths of implementations that inherit a default without creating edits for
them. During destination discovery, reuse original outlines and file selections for explicit definitions only within one
snapshot. Check permissions at each node and rescan each candidate’s changed files separately.

Batch the declaration and explicit definitions for several destinations so the guest parses the snapshot once per batch.
If the guest rejects the batch, retry each destination separately. Require one query group per request, in order. Check
that each group requests references to its own member and stays inside its verified subtree. Check the combined query
budget. For a qualified use or caller import outside those subtrees, require a resolved use of the member and verify the
old and new trait identities. Give these changes a separate check in the optional interface. Ask rust-analyzer for a
path visible from the caller’s module, including public re-exports. Send caller repairs to the guest once per file and
verify each returned range and replacement. Ordinary path repairs preserve the final identifier and existing dependency
imports are scoped to the moved code. Relaxing either check globally would permit unrelated edits.

Have the guest mark transfers that need dependency repairs in `query-batch`. Within a module, check the bindings and
skip dependency repairs. For each destination, send all marked transfers to `prepare-batch` so the guest parses the
workspace once. Check each plan against its own subtree and answers. Recheck each visibility grant. Compare uses and
glob imports of any dependency whose visibility changes in both builds.

### Verify one projected workspace

In `ardent-cli`, build all replacements against the original snapshot. Apply edits inside each subtree to its payload.
In the worker, merge imports by file, enclosing module and trait path. Ordinary and test builds can cite different first
callers. Plan qualified paths first. When deciding whether to replace a private import, exclude only the paths those
repairs change. Count uses inside blocks in the importing module. A nested module has its own imports. Count an explicit
trait qualifier once. For example, `Engine::start` needs `Engine` in scope, while `crate::Engine::start` does not. Keep
the original import if either build still needs it. Include its removal in the review if it loses its last use and the
caller needs no new import. Reject incompatible edits. Translate every moved range and every surviving use through the
combined edit set, including multiple moves within one file. Rescan each changed file and verify parentage, order,
attached annotations and descendants together. Independent previews would each see an incomplete trait and could
authorize conflicting edits.

Compare language server answers and worker evidence before and after projection. Map each old declaration, explicit
definition and inherited default to its expected counterpart. Check method calls, qualified paths, associated type
projections, constants, `Self` dependencies and existing trait object uses. Check unrelated calls in scopes that gain a
trait or default. Reject missing or ambiguous bindings, changes in which implementation a call selects and repairs that
would change generic bounds or supertraits. Reuse verified parameter substitutions for equivalent binders. Warn about
public changes beyond the reviewed project.

Check uses of the moved name throughout the project. For each changed import, also record the other member names it can
bring into scope or remove. Follow wildcard imports and check the same sites before and after the move. Count these
bindings against the existing limit of 16,384 uses.

When a call resolves to the trait declaration, compare the receiver and trait type arguments from rust-analyzer before
and after the move. Even a trait with no generic parameters can gain a default for `&Motor` that changes the receiver of
`(&&motor).reset()` from `Motor` to `&Motor`. Refuse the move if those arguments are unavailable. In particular, the
substitution API omits const arguments. For helper calls inside a moved member, compare the type arguments of the
function and its enclosing trait or impl. Check both declarations for const parameters. Reject calls whose const
arguments the worker cannot verify. For calls on `Self` through a supertrait, the worker already compares the full
supertrait bound, including constants. The helper’s own parameters still need a separate check.

For example, `Reader::read(self)` can keep the same function but switch from `Reader<u8>` to `Reader<u16>`. Use
rust-analyzer’s declaration links to compare named types by their declarations and enclosing parameters by position,
even inside a type such as `Wrapper<T>`. Translate declaration ranges through the edits before comparing them. When
comparing existing diagnostics, translate both ends of each range so a longer path inside an expression does not turn an
existing error into a new one.

### Leave build and test verification to the caller

Decision-12 assigns the user or agent responsibility for checking the program after a refactoring. Move must reject
conflicts that its rust-analyzer checks report in the affected code, including unsatisfied trait obligations. A lack of
diagnostics gives no assurance that the program compiles. Keep compiler checks in regression tests. Do not run a build
during preview or try to reproduce Rust’s type and borrow checkers in the worker.

For example, a default method that returns `*self` through `&self` can fail to compile after it leaves a trait that
requires `Copy`. The user or agent can catch that failure by building the project. A call can still resolve to
`Base::val` but switch from the `Base<u8>` implementation to `Base<u16>`. Both versions can compile. Preserving which
implementation the call selects remains part of Move.

### Bind every effect to one approval

Include the sorted implementation pairs, default recipients, use bindings and both builds in the semantic digest.
Recompute them before publication and recovery, including when a new default recipient leaves the replacements
unchanged. Return the selected declaration’s projected node path and revision to later agent steps.

Pass the combined node path mapping to `ardent-cli` view transfer. Remap anchors, references and displaced nodes once.
The existing donor map stores one source per receiving view for file creation. To find the other donors, map the anchors
in the approved receiving view back to their original node paths. A node with no entry in that view creates no
dependency between writes. Check every donor against the receiving view’s permissions. For a new view, check that all
donors have the same permissions. Reject a cycle of view transfers at preview, before requesting approval. Recheck the
write order before publication and verify each receiving view before removing entries from any donor. Keep the original
and intended states in the existing approval so sync can resume only the outstanding writes.

## Risks / Trade-offs

- A conditional module or unresolved generic implementation can hide a match. Report the affected path and withhold the
  move when the worker cannot prove coverage.
- An extra implementation can gain a default without a text change. Show it explicitly in review and invalidate stale
  approval when that set changes.
- A file can both send and receive view entries. Test interrupted transfers and conflicting edits, including several
  donors and repeated labels. Preserve pending recovery data on conflict.

## Migration Plan

Ship the rebuilt Rust package with the host and worker. Older packages retain their existing moves. No project data
migration is planned. Resolve pending approvals with the matching versions before rolling back.
