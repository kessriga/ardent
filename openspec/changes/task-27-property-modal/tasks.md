# Tasks

## 1. Accept valid edit bindings for hidden properties

- [ ] 1.1 Update stored binding validation and its API documentation in `ardent-format`. Test a valid hidden row
      alongside rejected out-of-range, duplicate and undeclared bindings and fields without stored text.

## 2. Open and navigate the modal

- [ ] 2.1 Register the outline action and reuse property navigation in `ardent-tui`. Exercise the actual input handler
      with default and remapped keys, mixed and empty lists, and inline rows both open and closed.
- [ ] 2.2 Render the centered list, selection and empty state. Check rendered output with more rows than fit and after
      resizing. Verify that navigation and dismissal preserve the underlying node, folds and reading position.
- [ ] 2.3 Document `p`, the configurable outline action, modal navigation and Esc in the reader guide. Check the
      documented defaults against the keymap.

## 3. Edit the selected property

- [ ] 3.1 Share target lookup, editor state and reload handling across both lists. Test a hidden writable row and a
      same-name read-only row. Verify cancel, validation failure, successful save and target removal while a draft is
      open.
- [ ] 3.2 Exercise stored, string and formula editing through the modal. Verify the active editor and caret are visible,
      the selected definition or stored field receives the change and dismissal returns to the list.

## 4. Verify the change

- [ ] 4.1 Run `just check-fast` after each code or test-input fix, including the last. Format changed Markdown, read the
      Backlog task back and run `openspec validate --all --strict`.

## Workflow follow-up

- Archive the OpenSpec change in the implementation PR. Leave full-suite verification open until the maintainer confirms
  `just check` on the final changes.
