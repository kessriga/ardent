# Outline browser delta

## ADDED Requirements

### Requirement: View multiline text without editing

The browser SHALL provide a configurable view-text command, bound by default to `v`, for multiline property values and
proposed plan arguments. The read-only viewer SHALL use the multiline editor window layout and support scrolling by
wrapped line and by page. In the property viewer, a single-line `system.node.content` SHALL show its value on the row.
Multiline content SHALL show `content: (N lines)` and open its full value with the view-text command, including when the
property is writable.

#### Scenario: Inspect a read-only property

- **WHEN** the reader selects a read-only multiline property and presses `v`
- **THEN** the viewer opens at the beginning of its text
- **AND** the viewer removes the indentation shared by nonblank lines and preserves nested indentation and blank lines
- **AND** typing and edit commands leave the value unchanged
- **AND** Esc returns to the same property after scrolling

#### Scenario: Read single-line content

- **WHEN** the reader selects a populated single-line `content` row and presses the view-text key
- **THEN** the read-only View content window opens with the full value
- **AND** Esc returns to the selected row

#### Scenario: Read the original source

- **WHEN** the reader selects a node’s `source-range` and presses the view-text key
- **THEN** the read-only viewer opens the exact source slice, preserving markers, indentation and line breaks
- **AND** the command works for single-line and empty ranges

### Requirement: Compose a question from the outline

With a selected outline node and a hosted agent available, the browser SHALL bind `:` by default in normal outline
navigation to put the visible insertion cursor in the bottom message bar. When the agent is ready for a new exchange,
Enter SHALL send a nonblank draft once with the selection at submission and open Ask agent showing the submitted
question. Esc SHALL discard the draft and restore outline focus. The browser SHALL preserve the draft and cursor when
diagnostics or progress arrive.

#### Scenario: Submit text from the bar

- **WHEN** the reader selects `notes.md#list.1`, presses `:`, types `Explain q: why?` and presses Enter
- **THEN** the modal opens with the label `Ask agent: notes.md#list.1` and shows `You` beside `Explain q: why?`
- **AND** the opening shortcut contributes no character to the submitted text

#### Scenario: Cancel or leave the draft blank

- **WHEN** a warning arrives while the reader edits the draft
- **THEN** the warning remains readable and the reader can continue editing at the same cursor position
- **WHEN** the reader presses Esc, or submits only whitespace
- **THEN** the agent receives no request and the transcript gains no turn
- **AND** Esc returns focus to the outline

#### Scenario: Another request is pending

- **WHEN** the reader tries to submit a new bar question while an earlier request awaits a result or a decision
- **THEN** the draft keeps focus and its cursor position, and the bar names the pending target and offers Tab to reopen
  it
- **AND** the submission neither replaces the pending request nor approves an edit
- **AND** Tab opens the pending request and preserves the draft until the reader returns to the bar

### Requirement: Read and continue a conversation in Ask agent

The default outline key `G` SHALL open the modal directly or reopen the current exchange. The default keymap and hints
SHALL identify the modal with uppercase `G` and release lowercase `g`. The modal SHALL own its input while open. Its
label SHALL show `Ask agent: <node path>`. The transcript SHALL wrap long turns, support scrolling and distinguish `You`
from `Agent` with visible labels. Esc SHALL close the modal and return focus to the outline.

#### Scenario: Start directly and type a follow-up

- **WHEN** the reader presses `G` on a selected node before starting a conversation
- **THEN** Ask agent opens for that node with its own input ready for the first question
- **WHEN** the reader types `Explain A:B` into that input and presses Enter
- **THEN** the modal submits that text and keeps focus inside the modal
- **AND** the colon in the modal opens no message-bar editor

#### Scenario: Read a reply longer than the window

- **WHEN** an agent reply wraps across several pages
- **THEN** the reader can scroll from the question to the last line of the reply and back
- **WHEN** the reader closes the modal, browses to another node and presses `G`
- **THEN** the modal restores its reading position, exchange and target label

#### Scenario: A reply arrives while browsing

- **WHEN** the reader closes the modal with Esc while awaiting a reply and the reply arrives
- **THEN** focus stays in the outline and the message bar indicates a reply is ready with the configured reopen key
- **AND** reopening the modal shows the reply once
- **WHEN** the modal has no outline shortcut and the message bar has one
- **THEN** the notice gives the configured bar shortcut followed by Tab

#### Scenario: An existing shortcut uses an agent default

- **WHEN** a personal outline binding already uses `:` or `G` and the corresponding agent binding uses its default
- **THEN** the personal binding and the other browser preferences stay active
