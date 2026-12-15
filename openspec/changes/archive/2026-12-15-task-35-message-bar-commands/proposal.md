# Run commands from the message bar

## Why

TASK-35 lets readers who know a command type it with its arguments on the current selection. Today the command menu
accepts a filter, and the message bar sends every question to the hosted agent.

## What Changes

- Press `:` on an outline node or a concrete property, inline or in the property modal, to type in the message bar. Keep
  `>` on a selected row for the command menu and `C` for the read-only Commands catalog.
- **BREAKING** A leading `>` in the message bar reserves the draft for a command. Even an invalid command stays local.
  To send a question beginning with a literal `>`, use the Ask agent modal.
- Accept qualified names and unambiguous short names. On an eligible Rust impl, `>create rust.fn reset` and
  `>system.create rust.fn reset` open the same review.
- **BREAKING** Use Rename’s Actions review for creation through `o`, the Actions list, the command menu and the message
  bar. Enter finishes the draft. The review uses the displayed approval key (normally `y`) to create the child.
- Show the command menu’s aligned columns directly above the input. Enter leaves incomplete names alone. Tab completes
  applicable commands, child types and declared choices. Accept quoted arguments and use existing pickers, drafts and
  prompts to collect missing values. Keep the draft editable after errors and let Esc cancel.
- Run commands without a hosted agent. Send ordinary questions with the selected node and, when applicable, the
  qualified property. Keep that context for follow-ups.
- Add a browser glossary to the README and document the shortcuts and examples together.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `outline-browser` covers the shared message bar, completion, command invocation and the displayed conversation target.
- `hosted-agent` carries the selected property with its owning node in requests and conversation history.

## Impact

The terminal browser in `ardent-tui` shares discovery and execution with the command menu. The hosted agent adapter in
`ardent-cli` passes the additional selection context to the model. The command contract from TASK-33 binds arguments and
enforces review. The CLI and typed commands share the creation preview scope calculation in `ardent-core`. The change
needs no new dependency or on-disk format.

New commands, shell execution, user-defined aliases, changes to action grants and command input in the Ask agent modal
are out of scope.
