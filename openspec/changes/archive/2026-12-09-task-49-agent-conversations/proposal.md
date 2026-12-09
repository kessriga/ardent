# Proposal

## Why

TASK-49 gives readers a short path from an outline node to a question about it. The message bar has room for the
question. A modal gives long answers room to wrap and scroll and lets the reader refer to earlier turns.

## What Changes

- Press `:` in outline navigation, type a question, and press Enter to send it and open the agent modal.
- **BREAKING** The default shortcut to open or resume Ask agent changes from `g` to `G`.
- Give the modal its own input, a target label such as `Ask agent: notes.md#list.1`, and one project transcript with
  turns labeled **You** and **Agent**. Keep the transcript until the browser closes.
- Support plain answers alongside clarification questions and explicitly approved edit plans.

Command interpretation, saved transcripts and managing multiple chats are outside TASK-49.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `outline-browser` covers composing a question in the message bar, modal input, focus and key bindings.
- `hosted-agent` covers conversational replies, target context across turns, session history and plan approval.

## Impact

The TUI owns the draft and transcript. The CLI supplies the project context and validates agent replies. Update their
shared request and reply types, the bundled keymap, key hints, README and terminal tests.
