# Design

## Context

Decision-12 assigns source writes and sync to Ardent and gives a single grant authority over the selected subtree.
`#root` already grants the primary name edit. At present, node edits take a text argument, their verifier expects the
target to survive, the outline action list displays signatures, and agent review requires at least one argument.
Deletion changes all four assumptions.

## Goals / Non-Goals

Use one host operation for the outline, CLI and approved agent plans. Keep terminal interaction in `ardent-tui`, plugin
execution in `ardent-format` and project writes in `ardent-cli`. The user or agent owns any later repairs to callers,
imports or links.

## Decisions

### Declare the grant once in ardent-core

Add `delete-node` to the built-in actions declared by `#root`. The declaration has zero arguments, targets the selected
node and covers its descendants. Expose that declaration in the existing tag inspector. Carry a concrete deletion offer
in the core action interface with its revision and target. Keep the primary text editor independent of this action.
Repeating the grant in plugin types or requiring a project tag would give different defaults to nodes with the same
capability.

Use the current anchored `disabled-actions` list and its existing resolution rules. A local disable applies to direct
invocation on that node. Checking every descendant's direct permissions during deletion would contradict the subtree
grant in decision-12.

### Let the owning format describe the removal

Add an optional deletion interface to `wit/format.wit`. For the reviewed source and selected scan node, return either no
support or a bounded byte extent, distinguishing the node's source from any adjacent separator bytes. The guest supplies
offsets and the host constructs the candidate by excising those bytes. Returning replacement text would grant a deletion
more power than it needs. Keep existing component exports compatible.

In `guests/rust`, use the annotation-inclusive outline extent (decision-6) and the enclosing Rust syntax to identify
required separators. In `guests/markdown`, use the resolved outline extent, including section nesting by level
(decision-5), and inspect the enclosing block for boundary effects. A heading's syntax capture alone would leave its
section behind. For both plugins, apply the rule to every written node whose removal preserves the rest of the outline.
Omit an offer when removal would also erase a required parent, merge survivors, or leave invalid syntax. Use the same
eligibility checks at discovery and execution.

Represent each Rust outer attribute and doc comment as a child of the declaration it annotates. An ordinary comment does
not interrupt attachment. This revises the ordinary-comment boundary in decision-6. A declaration spans from its first
annotation through its end, so removing it also removes intervening comments. Deleting a single annotation preserves
those comments and the owner. Inner annotations belong to the enclosing scope.

### Verify the surviving outline in ardent-cli

Use the existing project lock, tracked-file selection, revision binding and action restrictions. Recheck format
ownership, support and the target's effective permission. Reject file roots, absent source and extra arguments. In
`ardent-format`, validate offsets against the reviewed bytes. Require the extent to cover the selected node, except for
shared blank lines, a shared line ending and any container prefix on the surviving line. Constrain extra bytes to
adjacent separators and reject boundary claims that consume unrelated text. A successful parse alone cannot detect
deletion of an unrelated comment.

In the shared CLI action host, rescan the candidate before publishing. Compare its outline with the original after
excluding exactly the target and its descendants. Match survivors in order by parent correspondence, type, kind,
intrinsic label and source position adjusted for the removed bytes. Account for containing ranges and section endpoints
that shift at a boundary. Derive the parent's resulting path from this correspondence. Requiring all old paths or
ancestor fingerprints to match would reject legitimate edits, especially among repeated labels. Use the existing checked
single-file replacement and post-write sync path. A retry after a committed deletion runs sync only.

### Give each caller the same result

Expose the offer and zero-argument invocation through the existing CLI action commands. In `ardent-tui`, press `d` or
activate the delete row in the outline action picker to confirm the exact revision-bound target and subtree scope. On
cancellation retain the selection. After successful sync select the returned parent, including a file root.

In the `ardent-cli` hosted plan schema, review and executor, accept the empty argument list for delete. Show the subtree
scope at review. Resolve a reference to a delete step as its parent, then check the next action on that parent. Extend
the existing checks for targets displaced by an earlier step to include the removed subtree and sibling paths affected
by renumbering. If a reviewed target cannot be identified safely, require fresh review before using it. Plan approval
already authorizes execution.

## Risks / Trade-offs

- Rust annotations, inline declarations, commas and CRLF line endings can move the byte boundary. Verify exact surviving
  bytes on both sides, including unrelated comments.
- Equal ranges can describe different nodes, such as a Markdown list and its only item. Verify the parent survives. If
  deleting that item would remove the list, only the complete list qualifies.
- Markdown can parse successfully while changing the outline. Exercise peer and enclosing section boundaries, unoutlined
  section text, and repeated headings.

## Migration Plan

Ship the optional component interface with rebuilt Rust and Markdown packages. Scanner-only and older component packages
continue to scan and offer no deletion. Existing projects inherit the grant when they use an updated plugin. Projects
can disable the action per instance using the current restriction mechanism.
