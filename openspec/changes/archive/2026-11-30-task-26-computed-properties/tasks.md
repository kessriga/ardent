# Tasks

## 1. Bound CEL evaluation

- [x] 1.1 Qualify a CEL evaluator against the three documented formulas, including nested filters, large intermediate
      values and a low test budget. Verify that work stops at the limit and that an independent small formula still
      runs. Record the evaluator choice and measured limits in the design.
- [x] 1.2 Compile rules once and report syntax errors, missing fields, unsupported results and budget exhaustion.
  Exercise each failure beside a valid formula and verify the diagnostic names the failed property.

## 2. Read project rules and document inputs

- [x] 2.1 Add the optional format/kind rule mapping to project configuration. Test a schema-1 config with and without
  the setting, duplicate or reserved names, and a plugin picker save that preserves the rules.
- [x] 2.2 Supply the current node, descendants, format properties and typed stored entries to CEL. Test nested headings,
      empty sections, plain items, duplicate deadlines, orphans and a disabled plugin. Verify an unavailable input
      produces a diagnostic when a formula needs it.
- [x] 2.3 Add working README examples for checked, total and unfinished-with-deadline counts. Load those rules in a test
      and verify the three values against a Markdown document with a stored deadline.

## 3. Show and refresh the results

- [x] 3.1 Add the read-only property rows. Test edits to source, formula, view data and plugin availability and verify
  values refresh, failed values disappear, and existing writable rows still address their original fields.
- [x] 3.2 Parse the name template and substitute scalar values once. Test bare and braced names, literal dollars,
  missing values, malformed placeholders and a label containing dollar signs.
- [x] 3.3 Render the optional name and document the interpolation syntax in the README. Exercise the documented progress
      template in the browser, including a transition from 3/5 to 4/5, an empty section, ordinary-label fallback,
      sibling positions, and selection of the same node path and source range after refresh.

## 4. Verify the change

- [x] 4.1 Run `just check-fast` after every code or test-input fix, including the final one. Format changed Markdown
      with `just fmt-md`, validate with `openspec validate --all --strict`, and read the task back via Backlog.

## Workflow follow-up

- The maintainer runs `just check` on the final code. Record that result in TASK-26 before checking the verification
  item. Archive the change in the implementation PR.
