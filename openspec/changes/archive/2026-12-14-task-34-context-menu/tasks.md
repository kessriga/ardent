# Tasks

## 1. Search commands on a property

- [x] 1.1 Separate menu selection from plugin execution in `ardent-tui`. Test opening and dismissing the menu on inline
      and modal properties, including hidden rows, unavailable commands and two properties named `due`.
- [x] 1.2 Reuse dropdown rendering and fuzzy matching. Test title and ID searches, duplicate titles, plain j/k,
  Ctrl+j/Ctrl+k, arrows, Backspace, empty matches, scrolling, upward placement and resize.
- [x] 1.3 Run the selected property command through the existing runner. Extend terminal tests to verify that the query
      stays out of prompts, cancellation preserves the view and Next date updates only the chosen property.
- [x] 1.4 Update property hints and the README date example. Check the displayed keys against a remapped binding and the
      documented filter against the date commands.

## 2. Open the same menu on an outline node

- [x] 2.1 Bind `outline.run_command` to `>` and show the configured hint. Test personal overrides, existing conflicting
      shortcuts and isolation from editors, inspections and single-file browsing.
- [x] 2.2 Discover node commands asynchronously with the current grants. Test denied actions, lookup errors, resize,
  Esc, a late reply after reopening and a refresh that invalidates a node or property choice.
- [x] 2.3 Route Create and workspace commands through the existing draft and review flows. Test that Create uses the
      chosen parent, rename waits for approval and stale or revoked requests leave files unchanged.
- [x] 2.4 Update the README keyboard table and node examples. Verify that the catalog remains read-only and the action
      list, create and rename shortcuts still work independently.

## 3. Verify the complete change

- [x] 3.1 Run `just check-fast` during implementation and after each review fix. Confirm it passes after the last code
      or input change.
- [x] 3.2 Format changed Markdown with `just fmt-md`, read TASK-34 through Backlog and run
  `openspec validate --all --strict`. Verify that the spec covers all three acceptance criteria.
- [x] 3.3 After review, record the maintainer's passing `just check` for the final changes in TASK-34. Run the full gate
      only if delegated.

## Workflow follow-up

- Archive the change in the implementation PR. Verify the updated outline browser spec and finish TASK-34 in that PR.
