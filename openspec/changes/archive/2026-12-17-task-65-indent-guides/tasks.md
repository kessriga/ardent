# TASK-65 implementation checklist

## 1. Draw connectors in Explorer

- [x] 1.1 Draw connectors in `ardent-tui`. Test nested siblings, only children and odd or insufficient widths.
- [x] 1.2 Connect Explorer entries. Test folding, offscreen siblings, cursor and open-file colors and scan errors.
- [x] 1.3 Explain the connectors in `README.md`. Check the example against Explorer with the same files.

## 2. Connect outline and property rows

- [x] 2.1 Connect outline nodes. Test a hidden last sibling, an offscreen parent, label colors and fold markers.
- [x] 2.2 Check the displayed roots and last children in Tags, Commands, Project Settings and User Settings.
- [x] 2.3 Connect inline properties. Test that folding the node changes the last property’s arm to an elbow.
- [x] 2.4 Include indented drafts. Test caret and dropdown alignment in narrow and wide panes.
- [x] 2.5 Connect Inspector rows. Test list and reference folds, group separators and paging through a long value.
- [x] 2.6 Distinguish guides from borders in `ardent-cli` browser tests. Check a nested selection’s cursor and label.

## 3. Connect action lists and reviews

- [x] 3.1 Connect action choices and arguments. Check that a wrapped description shows its arm only once.
- [x] 3.2 Connect edit previews and agent plans. Test nested arguments, files, targets and wide characters at wraps.
- [x] 3.3 Page into a wrapped replacement. Check that the selected row keeps its guides and highlight.
- [x] 3.4 Verify flat menus, Source, text viewers, proposed values and transcripts keep literal text unchanged.

## 4. Verify the change

- [x] 4.1 Run `just check-fast` after code or test changes during implementation and review, including the last fix.
- [x] 4.2 Run `just fmt-md` on changed Markdown, review the diff and read TASK-65 back through Backlog.
- [x] 4.3 Confirm `openspec validate --all --strict` passes.

## Workflow follow-up

- After implementation and review, record the maintainer’s passing `just check` run or the delegated result before
  checking the verification item in TASK-65.
- Archive the change, verify the resulting spec and complete TASK-65 in the same pull request.
