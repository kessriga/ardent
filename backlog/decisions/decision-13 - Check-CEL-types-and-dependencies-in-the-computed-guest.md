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

Ardent supplies the environment. CEL evaluates the expression. Ardent observes the execution. No Ardent-specific
analysis of expression structure may determine which runtime values are available.

Keep `cel` 0.16.1 for execution. Use `cel-core` 0.5.1 to check declarations against Ardent's record fields and provider
signatures in the computed WebAssembly guest. A formula must compile in the shipping evaluator as well as pass the
checker.

In the 88-case comparison, the CLI with this checker rejected 36 of 38 invalid declarations. A separate call to the
guest flagged 32, including two property type errors the CLI missed. The host alone caught six violations involving
invariant inputs and required dependencies. Both checks accepted all 50 valid cases. The upstream component added about
360 KiB and its median compilation took 0.11 ms longer than the rebuilt control in this run.

The host binds names in the declaring owner's scope. Each reference has one binding. The computed guest checks the
original expression against that scope and compiles it with the shipped evaluator. Use the upstream checker for known
names, types and permitted calls. Do not simulate branches, predict collection positions or implement another
interpreter. The evaluator determines which inputs a calculation reads. A successful evaluation covers those inputs
alone. A predicate can first fail when a node gains a child.

Use native CEL structs for nodes, properties, tags and actions. Bind a property argument and an explicit lookup such as
`property(task.count)` to the same declaration. Include the owner's identity. Expose bounded metadata through
`properties`. Keep proposed values separate. A comparison with text compares different types.

Let CEL resolve variables as it runs. A dynamic lookup fetches the key CEL selected. Iteration, size and map equality
fetch the complete map. Charge the initial input and all replies against one input and execution budget. Use executed
reads to schedule calculations. Check every move against its own placement arguments.

Preserve CEL text during a property rename. Validate the proposed project as for any other edit. A short name can
resolve differently after a rename. A lookup can fail for the first time on a later invocation. Report failures when
they occur.

## Consequences

A requirement constrains the effective result. A formula may guard an optional input. A successful `null` leaves the
property absent. A failed calculation leaves an invalid value and its cause. Neither satisfies a requirement. Preserve
the entity, formula and local contributions. Allow readers to save, reopen and repair invalid property formulas. Report
declaration errors during sync and runtime failures on the affected receivers. Never execute a rejected program. Use
actual reads to detect cycles. Ask only for inputs that the action or format needs to construct the result. A missing
property or a failed invariant produces a diagnostic on the saved entity.

Keep permission, purity, provider and result checks. Only Boolean true satisfies a rule. Invariants cannot read
arguments or time. Only discovery may defer missing arguments. Recheck preconditions with current typed arguments and
one clock snapshot per action.

Invalidate the compiled program when the text, scope, declarations, action signature, provider signatures, result policy
or language environment change. Never cache a successful precondition or a clock reading. Keep the existing memory,
fuel, iteration and input limits. A checker failure must not cause the host to skip a check.

The TASK-66 corpus records the original comparison. TASK-68 checks the same cases against real schemas, distinguishes
declaration failures from execution outcomes and exercises the packaged guest. Seven former rejections depend on actual
values or requirements. The original measurements remain historical evidence.

## Alternatives

Analyzing possible reads in Ardent would require reproducing CEL's rules for branches, aliases and collections.
Maintaining a fork would tie Ardent to a second copy of the interpreter. Keep the upstream libraries and exercise the
same expressions against complete and deferred inputs.
