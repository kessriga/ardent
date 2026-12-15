# TASK-35 implementation

## 1. Share message bar input

- [x] 1.1 Open the bar from a project node or concrete property. Test personal remaps, inline and modal focus, Esc,
      warning visibility and cursor position. Verify that `>` on a row still opens the command menu.
- [x] 1.2 Route the current draft by prefix before checking agent availability. Test adding and removing `>`, empty
      input, literal modal text, pending questions and commands without an agent. Assert that failed commands send no
      turn.
- [x] 1.3 Add a browser glossary to the README. Check the definitions of pane, message bar, command line, command menu,
      Commands catalog, inline draft, Inspector and Ask agent modal against the key table and on-screen labels. Use
      “message bar” consistently for the area that also shows startup status.

## 2. Discover and complete commands

- [x] 2.1 Share the menu's discovery and cancellation paths. Compare menu and bar results on a node, two properties with
      the same short name and a read-only row. Test sync retry, replacement of the selection and late results.
- [x] 2.2 Parse quoted arguments and resolve exact qualified and unique short names. Test collisions, silent Enter on an
      incomplete name, unknown names, whitespace, escapes, empty strings, incomplete quotes and Unicode cursor
      positions.
- [x] 2.3 Complete the current token with Tab. Test names, permitted child types, declared choices with spaces and
      preservation of later arguments. Check that the dropdown meets the input and aligns command IDs. Test resize in a
      narrow terminal and Tab with a pending conversation.
- [x] 2.4 Document completion, quoting and the shortcuts in the README. Verify the examples and a property key remap
  against the browser tests.

## 3. Invoke the selected command

- [x] 3.1 Pass supplied values to Create. Test the picker, partial drafts, denied children and both spellings of
      `>create rust.fn reset`. Compare the Actions review for both spellings, `o`, the command menu and the Actions list
      with Rename. Check folding, multiline values, rejection and a single insertion after explicit approval.
- [x] 3.2 Pass workspace arguments to the existing interaction. Test rename with and without a name and verify that a
      stale preview cannot write. Check the documented Create and Rename examples in terminal tests.
- [x] 3.3 Supply property arguments and prompt only for missing inputs. Test invalid values before provider invocation,
  cancellation and direct request validation. Verify that each date command edits only the selected property.
- [x] 3.4 Show complete and partial commands in the README. Compare the prompts, errors and review steps with the
  terminal examples and confirm that a failed command stays editable.

## 4. Retain the agent's target

- [x] 4.1 Carry the qualified property with its owning node through requests, labels, history and the hosted agent
  adapter. Check the captured prompt and transcript for two properties on one node, a read-only property and a fresh
  node question. Exercise modal follow-ups and clarifications after navigating away.
- [x] 4.2 Update the README's agent examples. Verify a property question and a literal leading `>` in Ask agent against
      the conversation fixture.

## 5. Integration checks

- [x] 5.1 Run `just check-fast` after each code or input change, including the last review fix. Confirm the browser,
  command and agent checks pass together.
- [x] 5.2 Run `just fmt-md` on changed Markdown, review the diff, read TASK-35 through Backlog and run
  `openspec validate --all --strict`. Verify the task and both specs agree with the examples.
- [x] 5.3 Record the passing `just check` after the last fix. The maintainer delegated this run.

## Workflow follow-up

- Archive the change in the same PR as the implementation. Verify both merged specs, update the task reference and read
  the completed task back through Backlog.
