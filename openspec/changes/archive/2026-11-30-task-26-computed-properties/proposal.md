# Proposal

## Why

TASK-26 lets a reader see progress beside a heading such as `Installation steps [3/5]`. Today a reader must inspect
individual checkboxes and their stored deadlines to answer those questions.

## What Changes

- Let projects select nodes by format and kind and define read-only properties with Common Expression Language (CEL).
  Decision 11 chooses CEL and describes the checked-item and unfinished-with-deadline counts.
- Add an optional presentation template, `name: '$label [$checked_count/$task_count]'`. A checkbox edit updates the
  outline row. The Markdown heading, node path and anchor retain their meanings.
- Refresh results when source, stored fields or rules change. Identify failed formulas and enforce an evaluation budget.
- Document working rules for all three counts. Source editing, writable computed properties, and plugin interfaces are
  outside the scope of this change.

## Capabilities

### New Capabilities

- `computed-node-properties` covers formula inputs, evaluation, refresh and error reporting.

### Modified Capabilities

- `ardent-layout` defines project rules in the existing configuration file.
- `outline-browser` displays computed properties and formats a node's outline row.

## Impact

The project configuration gains an optional setting. The CLI evaluates formulas for the open document and supplies
read-only values and display names to the terminal browser. Implementation needs a CEL evaluator with an enforceable
work limit. The existing Markdown format plugin already supplies checkbox state.
