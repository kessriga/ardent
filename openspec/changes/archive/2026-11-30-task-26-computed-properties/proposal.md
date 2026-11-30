# Proposal

## Why

TASK-26 lets a reader see progress beside a heading such as `Installation steps [3/5]`. Today a reader must inspect
individual checkboxes and their stored deadlines to answer those questions.

## What Changes

- Let a project author define properties for one exact node path with Common Expression Language (CEL). Decision 11
  chooses CEL and describes the checked-item and unfinished-with-deadline counts.
- Add an optional presentation template, `name: '$label [$checked_count/$task_count]'`. A checkbox edit updates the
  outline row. The Markdown heading, node path and anchor retain their meanings.
- Refresh results when source, stored fields or rules change. Identify failed formulas and enforce an evaluation budget.
- Show checked and total counts only on the evening East ladder in the example. Let readers edit a string template in
  place or open a formula in a floating editor.

## Capabilities

### New Capabilities

- `computed-node-properties` covers formula inputs, evaluation, refresh and error reporting.

### Modified Capabilities

- `ardent-layout` defines project rules in the existing configuration file.
- `outline-browser` displays computed properties and formats a node's outline row.

## Impact

The project configuration gains an optional setting. The CLI evaluates formulas for the open document and supplies
values, names and editable definitions to the terminal browser. Implementation needs a CEL evaluator with an enforceable
work limit. The existing Markdown format plugin already supplies checkbox state.
