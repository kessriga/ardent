---
id: decision-13
title: Check CEL types and dependencies in the computed guest
date: '2026-12-19 11:43'
status: accepted
---
## Context

[Decision 11](./decision-11%20-%20Users-define-computed-node-properties-with-CEL.md) lets readers write formulas in
Common Expression Language (CEL). A task can have no children today and gain one tomorrow. A precondition such as
`children.all(c, c.name.matches(2))` passes on the empty list even though the pattern must be a string. Loading or
editing the rule should catch this error.

Core, the CLI and the computed guest each interpret part of a formula. They see different function declarations. A
property rename also relies on quoted text. The
[comparison](../docs/doc-5%20-%20CEL-validation-measurements-for-TASK-66.md) shows how these differences affect project
and plugin formulas.

## Decision

Use one bounded analysis in the computed WebAssembly guest. Keep `cel` 0.16.1 for execution. Use `cel-core` 0.5.1 for
static checking with an adapter for Ardent's record fields, literal keys and provider signatures. Keep the guest's
analysis of reads before macro expansion. The host must consume a single result for the exact expression and
environment. A formula must compile in the shipping evaluator as well as pass the checker.

In the 88-case comparison, the CLI with this checker rejected 36 of 38 invalid declarations. A separate call to the
guest flagged 32, including two property type errors the CLI missed. The host alone caught six violations involving
invariant inputs and required dependencies. Both checks accepted all 50 valid cases. The upstream component added about
360 KiB and its median compilation took 0.11 ms longer than the rebuilt control in this run.

The host resolves names in the declaring owner's scope. It supplies the receiver's declarations, typed action arguments,
available inputs, provider signatures, forbidden effects and expected result. The guest returns diagnostics with source
locations, types, references to selectors and reads on the receiver, children and descendants. Keep named reads distinct
from a whole map. A dynamically selected property can have a dynamic value. Its selector still has a known type.

Use this result when loading and editing declarations and before invocation. Check the expected result type of every
property, including optional and required properties, even when the host has no dependencies to resolve. Keep schema
checks in Core. Reject known errors even in an unused branch or a comprehension over no items. Keep host checks for
permission and effects, and keep the guest's ban on effects. The host checks required inputs transitively, including
inherited formulas and cycles. A read of `this.value` uses the local contribution. It adds no dependency on the
effective property.

A rename must preserve the resolved references or stop before writing and name the blocking rule. Treat a selector whose
value cannot be proved independent of the old key as a possible reference. Never rely on finding the quoted key in the
formula text.

## Consequences

Keep runtime checks for absent or invalid data, dynamic types, provider identity and failure, and exhausted budgets. A
property may return `null` successfully. Absence cannot satisfy a requirement. Only Boolean true satisfies a rule.
Invariants may guard optional inputs and may not read arguments or time. Only discovery may defer missing arguments. At
execution, preconditions receive typed arguments and one fresh clock snapshot for the action.

Invalidate the analysis when the text, scope, declarations, action signature, provider signatures, result policy or
language environment change. Never cache a successful precondition or a clock reading. Keep the existing memory, fuel,
iteration and input limits. A checker failure must not cause the host to skip a check.

TASK-68 must pass the corpus with actual project schemas and the same diagnostics at load and edit time. The spike uses
a fixed schema. In particular, test same-name properties, inherited scopes and changing providers. Check the cost of
passing large environments before changing the component interface.

## Alternatives

If the maintained checker rejects valid formulas, loses known errors or exceeds the budget during integration, keep the
current evaluator and consolidate Ardent's checks on its unexpanded syntax tree. Before switching, extend the fallback
to preserve nested collection types, validate property keys and infer the element type returned by `only()`. This is an
implementation choice for the whole release. Do not retry a rejected declaration with a weaker checker. Restricting the
language would need a separate proposal and migration plan.
