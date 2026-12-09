# Implementation tasks

## 1. Hosted replies and conversation context

- [x] 1.1 Extend the request and response types, Codex instructions, output schema and decoder to support plain answers.
  Exercise text, clarification, tag and edit responses through the CLI decoder and reject malformed replies.
- [x] 1.2 Pass prior turns, speakers and targets into follow-ups. Test a read-only answer followed by “Why?”, a target
  change and a clarification after a revision change. Verify chat text cannot authorize any executor.

## 2. Modal and transcript

- [x] 2.1 Store the transcript and active exchange in the browser independently of the visible modal. Test direct
  opening, hiding, a late reply, resuming after browsing elsewhere and empty history in a new browser session.
- [x] 2.2 Render the target label, target changes, speaker labels, wrapped replies and modal input. In a narrow test
  terminal, read the final line, scroll back, reopen at the same position and send text containing a colon.
- [x] 2.3 Preserve explicit approval, cancellation, progress and retry behavior. Adapt the existing project dialog tests
      to verify that closing while awaiting a reply keeps it and retrying a failed sync never repeats a write.

- [x] 2.4 Present validated plan steps as a numbered, foldable outline. Start every step folded, keep target and action
      above the arguments, and preserve whole-plan approval. Use the shared read-only multiline viewer for replacement
      code and multiline properties. Verify scrolling, shortcut remapping, and return to the selected row.

- [x] 2.5 Make each plan detail and argument selectable, use lowercase labels and list referenced steps. Rename the
      public content action and preserve older action restrictions and commands. Show Rust body content and verify its
      single-line and multiline property rows.

- [x] 2.6 Use the Source passage when the format supplies no content. Show source byte offsets and open the exact range
      with `v`. Open single-line content with the same key. Remove shared indentation when viewing multiline content and
      plan arguments.

- [x] 2.7 Require a reason for each proposed edit and open it with `v`. Keep configured plan navigation distinct from
      approval. Preserve the cursor on wrapped rows and show the full target of a tag creation. Apply Rust body layout
      before preview and verify the approved bytes.

## 3. Outline entry and verification

- [x] 3.1 Bind `:` for message-bar input and `G` for the modal in the default outline keymap. Test submit, blank input,
  Esc, diagnostic arrival during typing, pending work, personal remaps and focus restoration.
- [x] 3.2 Update the README and key hints. Exercise the packaged browser with a test agent from the first bar question
      through a modal follow-up, a second target and reopening with `G`. Verify the labels against the documented
      example.
- [x] 3.3 During implementation and review run `just check-fast` after code changes. Format changed Markdown and run
  `openspec validate --all --strict`. At finalization record the maintainer's full gate result per AGENTS.md.

## Final verification

- Reconciled the approval and source-edit requirements with TASK-36.
- The maintainer delegated the final `just check`. It passed all 1,042 workspace tests and 11 recipe tests after the
  last fix.
