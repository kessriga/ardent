# Design

## Context

The TUI currently stores the prompt, clarification input, worker and progress log in the project dialog. The log clears
between operations. The CLI starts an ephemeral Codex thread per planning call and accepts a plan, tag proposal or
clarification. A plain answer has no representation. Backlog decision-12 places project tools and write approval in the
Ardent host.

## Goals / Non-Goals

Keep enough conversational context to answer a follow-up such as “Why?” and show the reader which node each exchange
concerns. All state belongs to the running browser. Command parsing, a session manager and on-disk history are outside
the change.

## Decisions

1. **Keep the transcript in the browser.** In `ardent-tui`, store turns, speaker, exchange target and reading position
   separately from the transient dialog and worker progress. Closing the modal releases focus. The browser continues to
   collect results while the modal is hidden. Reopening restores the exchange even if the outline selection changed.
2. **Share submission across both inputs.** The outline message-bar draft and the modal input use the existing editing
   and keymap conventions. Route modal keystrokes to the modal first. Starting an exchange from the bar captures the
   current node path and revision on Enter. Opening the first exchange with `G` uses the selected node. Modal follow-ups
   retain that target. A fresh bar question can change it. Store the target with the turn and render the label at a
   target change so older text keeps its meaning. Keep warnings and progress independent of either draft.
3. **Carry history through the existing host boundary.** Extend the request and reply types in `ardent-tui`. Supply
   role-labeled conversation context to `ardent-cli` with the current target identified separately. Add a plain-text
   answer to the Codex response schema, instructions and decoder. This reuses the ephemeral thread and existing project
   tools without introducing a persistent agent process. History supplies context only. For a fresh request read the
   current revision of its target. A clarification carries the original observed revisions.
4. **Preserve explicit review.** Only a validated proposal can create the existing one-use executor. Decisions made in
   chat have no authority over it. Keep progress, cancellation, retry after a committed edit, and project action dialogs
   on their existing paths. Keep one unresolved agent operation at a time. If a reader tries to send another question
   during one, preserve the draft and indicate how to return to the pending operation.

## Risks / Trade-offs

- A late result could be displayed under a newly selected node. Attach results to the submitted exchange, independent of
  focus. While a draft is open, a ready notice must preserve both its contents and its cursor.
- A long reply can displace the line being read. Wrap at the available width and retain the reading position on close
  and reopen. Keep complete turns available for scrolling throughout the browser session.
- A long transcript can exceed the model's context limit. Keep the display transcript intact if the host rejects a
  request and report the failure through the message bar. A history summarizer is outside this proposal.
- The active TASK-36 change also modifies `Approve each plan before execution`. When either change lands, reconcile the
  other delta against the accepted action spelling and conversation keys before archiving it.

## Migration Plan

Keep the configurable outline action `ask_agent` and change its bundled default to `G`. Explicit personal bindings
continue to work. Use the resolved keys in hints and reply notices. The in-memory transcript introduces no data
migration.
