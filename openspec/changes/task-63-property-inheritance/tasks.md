# Tasks

## 1. Property declarations and storage

- [x] 1.1 Declare intrinsic `value` and `formula` on `#system.property` in ardent-core. Test fixed formula lookup,
  type-derived bases, repeated local reads and the default `replace(this)`.
- [x] 1.2 Implement the approved declaration syntax and legacy mapping for project, prototype and node-local
      declarations. Round-trip explicit expressions, clears and omission. Test conflicting keys, property copies,
      existing computed expressions, templates and opening old projects without writes.
- [x] 1.3 Update README declaration and migration examples. Parse the examples in tests and check that `formula: null`
      and `formula: "null"` have distinct meanings.

## 2. Typed contributions

- [x] 2.1 Resolve replacement and list union through the existing prototype walk. Test shared ancestors, tag order,
  duplicate local items, equivalent numbers, reference identity, explicit absence, empty lists and scalar rejection.
- [x] 2.2 Route command membership through union. Test one command reached through distinct owners and verify disabling
      its action still prevents invocation. Preserve independent action grants and named child defaults.
- [x] 2.3 Carry local and effective values separately through CLI reads and action checks. Test a tag and a node with
      both local and inherited items and verify effective values never become stored copies.

## 3. Formula evaluation

- [x] 3.1 Extend the computed component interface, guest and host for optional typed results. Test null, empty text,
      zero, false, lists, Range, plugin values and invalid results. Rebuild and embed the evaluator as described in
      `guests/README.md` and verify the host loads the rebuilt component.
- [x] 3.2 Bind `this.value`, `replace(this)` and `union(this)` to the same core inputs in custom CEL expressions. Test a
      local calculation, filtered union, explicit clear, ancestor-only refresh and an inherited formula on two nodes.
- [x] 3.3 Extend dependency checks and diagnostics. Test direct and indirect cycles, missing keys, type failures,
  provider errors, work limits, independent successful results and absence on a required property.
- [x] 3.4 Document the CEL inputs and outcomes in README. Exercise the examples in formula tests, including a successful
      absent result with a default available.

## 4. Inspection and editing

- [x] 4.1 Show local inputs, formula ownership and effective results in ardent-tui. Test finite expansion, a cleared
      formula, an editable local contribution and a read-only provider on rows with the same label.
- [x] 4.2 Keep inherited union items visible during local edits. Test append, deletion of a shared item, clear,
  cancellation and required list validation inline and in the viewer. Retain replacement list editing behavior.
- [x] 4.3 Implement `@restore-value` for eligible local values and formulas. Test restoring a stored field and an
  explicit absence after sync and reopen, as well as stale, unauthorized and invalid writes.
- [x] 4.4 Replace the Boolean editor and remove inheritance detachment and confirmation. Verify changing formulas
  updates Markdown and Rust receivers without modifying their contributions. Preserve choice replacement prompts.
- [x] 4.5 Update README editing instructions. Verify the documented union example and both restore targets through the
      browser tests.

## 5. Integration and review

- [x] 5.1 Exercise migration, ancestor edits, local changes, sync, a cache rebuild and reopen in one project. Verify the
      saved declarations and view entries contain no copied inherited items or calculated results.
- [x] 5.2 During implementation and review run `just check-fast` after code or input changes, including the last fix.
      Format changed Markdown with `just fmt-md`, read TASK-63 back through Backlog and pass
      `openspec validate --all --strict`. Review the complete diff.

## Workflow follow-up

- At finalization the maintainer runs `just check` unless they delegate it. Record the passing result in TASK-63 before
  checking its verification item.
- Archive the change in the implementation PR and verify the merged specs with `openspec validate --all --strict`.
