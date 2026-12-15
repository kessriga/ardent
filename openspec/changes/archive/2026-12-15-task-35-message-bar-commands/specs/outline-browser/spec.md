## MODIFIED Requirements

### Requirement: Compose a question from the outline

In a project outline, the default key `:` SHALL focus the bottom message bar on a node or a concrete property, inline or
in the property modal. The insertion cursor SHALL stay visible. When the agent is ready, Enter SHALL send a nonblank
question once with the selection at submission and open Ask agent. Esc SHALL discard the draft and restore the original
focus. Diagnostics and progress SHALL preserve the draft and cursor.

#### Scenario: Submit text from the bar

- **WHEN** the reader selects `notes.md#list.1`, presses `:`, types `Explain q: why?` and presses Enter
- **THEN** the modal opens with the label `Ask agent: notes.md#list.1` and shows `You` beside `Explain q: why?`
- **AND** the opening shortcut contributes no character to the submitted text

#### Scenario: Cancel or leave the draft blank

- **WHEN** a warning arrives while the reader edits the draft
- **THEN** the warning remains readable and the reader can continue editing at the same cursor position
- **WHEN** the reader presses Esc, or submits only whitespace
- **THEN** the agent receives no request and the transcript gains no turn
- **AND** Esc restores focus to the same node or property

#### Scenario: Another request is pending

- **WHEN** the reader tries to submit a new bar question while an earlier request awaits a result or a decision
- **THEN** the draft keeps focus and its cursor position, and the bar names the pending target and offers Tab to reopen
  it
- **AND** the submission neither replaces the pending request nor approves an edit
- **AND** Tab opens the pending request and preserves the draft until the reader returns to the bar

#### Scenario: Ask about a property in the modal

- **WHEN** the reader presses `:` on `⁘issue.due` in the property modal, types “Why is this overdue?” and presses Enter
- **THEN** Ask agent opens with the owning node path and `⁘issue.due` in its label
- **AND** Esc returns to the same row in the property modal

#### Scenario: Keep personal shortcuts

- **WHEN** the reader remaps `outline.compose_agent` and assigns `:` to another property action
- **THEN** the remapped outline key opens the message bar and the personal property key remains active
- **AND** the reader can bind `properties.compose_agent` separately for inline and modal properties

### Requirement: Read and continue a conversation in Ask agent

The default outline key `G` SHALL open or resume Ask agent. The default keymap and hints SHALL show `G` and leave `g`
free. The modal SHALL own its input and show `Ask agent: <node path>` with the qualified property appended when
selected. The transcript SHALL wrap, scroll and label turns `You` and `Agent`. Esc SHALL return to the originating
selection or the suspended message bar draft.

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

#### Scenario: Send a literal command example

- **WHEN** the reader types `>create rust.fn reset` in the Ask agent input and submits it
- **THEN** the agent receives the literal text and the browser invokes no command

### Requirement: Create a child through an inline draft

By default, `o` SHALL open a temporary draft beneath a parent that permits creation. The draft SHALL select a sole type
automatically or offer permitted types in a dropdown at the selection. It SHALL preview the type and focus the first
outstanding property, if any. Completed drafts from `o`, the Actions list, the command menu and the message bar SHALL
use Rename’s Actions review. Only the displayed approval key SHALL write the edit.

#### Scenario: Name the function before committing the edit

- **WHEN** a reader invokes Create child on an inherent impl that permits only `rust.fn`
- **THEN** the draft appears under that impl with the name field focused
- **AND** typing `reset` and pressing Enter opens a folded `@create-node` step without writing the file
- **WHEN** the reader approves with the displayed key (normally `y`)
- **THEN** the browser submits the reviewed request once and selects the new child after sync

#### Scenario: Choose among permitted types

- **WHEN** several child types are permitted
- **THEN** the draft displays `child-type:` and aligns the dropdown with its value. The menu has a distinct background,
  a highlighted selection, one cell of horizontal padding, and no title or border.
- **AND** the reader can filter by typing, move with Ctrl+j/Ctrl+k or Down/Up, choose with Enter, and dismiss the menu
  with Escape

#### Scenario: Review the proposed child

- **WHEN** the reader unfolds a completed creation step
- **THEN** the review shows the child path, an expandable argument row and the same file and target groups as Rename
- **AND** unfolding the argument lists supplied values with the property viewer's circle glyph and qualified owner
  labels where needed
- **AND** the reader can open a multiline value in the text viewer
- **AND** Enter, a repeated approval key or a terminal too small to display the decision cannot approve the edit
- **WHEN** the reader rejects the edit or presses Esc
- **THEN** the review closes and leaves the parent selected and source and views unchanged

#### Scenario: Correct a duplicate name

- **WHEN** the Rust plugin rejects the submitted name because the selected impl already contains it
- **THEN** the message bar shows the reason, the name stays selected for correction, and the source pane keeps its
  contents and minimized state

#### Scenario: Cancel a draft

- **WHEN** a reader presses Escape while choosing a type or editing the draft
- **THEN** the draft disappears, the parent is selected and the source file keeps its original bytes

#### Scenario: Inspect a trait impl

- **WHEN** the selected trait impl has no permitted child types
- **THEN** Create child is unavailable and no draft appears

## ADDED Requirements

### Requirement: Distinguish commands from questions in the message bar

The first nonblank character of the current draft SHALL determine its destination. A leading `>` SHALL select command
input. The browser SHALL never submit such a draft as a question, including after lookup or validation fails. Other
nonblank text SHALL remain a question. Command input SHALL work without a hosted agent.

#### Scenario: Keep the opening gestures distinct

- **WHEN** the reader presses `>` on a selected outline node
- **THEN** the command menu opens for that selection
- **WHEN** the reader dismisses the menu, presses `:` and types `>`
- **THEN** the message bar offers command completions without running a command or opening Ask agent

#### Scenario: Edit the prefix

- **WHEN** the reader removes the leading `>` from `>create rust.fn reset` and submits the draft with an agent ready
- **THEN** the agent receives `create rust.fn reset` as a question and no command runs
- **WHEN** the reader submits `Why is x > y?` as a new question
- **THEN** the agent receives the entire question

#### Scenario: Work without an agent

- **GIVEN** the project browser has no hosted agent
- **WHEN** the reader submits a question
- **THEN** the bar explains that the agent is unavailable and keeps the draft editable
- **WHEN** the reader replaces it with a permitted command and presses Enter
- **THEN** the command starts without agent sign-in

### Requirement: Resolve a command on the selected target

The command line SHALL match the command menu for the selected node or property. Properties SHALL never fall back to
their owner’s commands. Enter SHALL accept a qualified ID or a unique final segment. With only a nonempty prefix and no
exact match, Enter SHALL do nothing. For missing, ambiguous or unavailable names the bar SHALL explain the problem, keep
the draft editable and run nothing.

#### Scenario: Disambiguate two commands

- **GIVEN** both `>alpha.rename` and `>beta.rename` apply
- **WHEN** the reader submits `>rename`
- **THEN** the bar names both choices and leaves the source and views unchanged
- **WHEN** the reader corrects the name to `>beta.rename` and presses Enter
- **THEN** only that command starts

#### Scenario: Keep an incomplete command editable

- **WHEN** the reader submits `>creat` while Create is highlighted as a completion
- **THEN** the draft, cursor and highlighted suggestion stay in place without a diagnostic, command or agent request
- **WHEN** the reader accepts the highlighted command with Tab
- **THEN** the line reads `>system.create` and waits for further input

#### Scenario: Run a command on one of two dates

- **GIVEN** a node has two populated writable dates, `⁘issue.due` and `⁘review.due`
- **WHEN** the reader submits `>nextDate` on the inline `⁘issue.due` row
- **THEN** only that date advances one day
- **WHEN** the reader submits `>datetime.previousDate` on `⁘review.due` in the property modal
- **THEN** only the second date moves back one day

#### Scenario: Reject an unavailable command

- **WHEN** the reader submits `>create rust.fn reset` on a read-only date whose owner permits creation
- **THEN** the bar reports that Create is unavailable on the property and keeps the text for correction
- **AND** the source, views and agent transcript remain unchanged

### Requirement: Complete the token at the cursor

The message bar SHALL suggest applicable commands, permitted child types and declared choices directly above the input.
Command titles and IDs SHALL use the menu’s two left-aligned columns. Tab SHALL insert the selected completion without
submitting or changing other tokens. In a question or empty draft Tab SHALL retain its conversation shortcut. Discovery
SHALL allow editing, resize and cancellation. Obsolete results SHALL have no effect.

#### Scenario: Align commands above the input

- **WHEN** the reader types `>` on a date that offers Next date and Previous date
- **THEN** both titles start in the same column and both qualified IDs start in the same column
- **AND** the last suggestion sits immediately above the input

#### Scenario: Complete a child type

- **GIVEN** the selected impl permits functions and excludes structs
- **WHEN** the reader types `>create rust.f reset` and places the cursor after `rust.f`
- **THEN** completion offers `rust.fn` and omits `rust.struct`
- **WHEN** the reader accepts `rust.fn` with Tab
- **THEN** the line reads `>create rust.fn reset` and no preview or write has occurred

#### Scenario: Complete a declared value while an agent request is pending

- **GIVEN** an applicable command declares a choice between `draft` and `ready for review`
- **WHEN** the reader selects `ready for review` with Tab in the command line
- **THEN** the bar inserts it as one argument and leaves the pending agent request untouched

#### Scenario: Cancel a lookup

- **WHEN** the reader resizes the terminal during discovery and presses Esc
- **THEN** the browser redraws and returns to the same selection, folds and scroll position
- **AND** a late result cannot reopen the bar, run anything or replace a newer draft

### Requirement: Supply command arguments and review edits

The browser SHALL accept positional arguments separated by whitespace and double-quoted strings containing spaces. It
SHALL keep supplied values, collect missing values through the command's existing interactions and preserve all
validation and approval checks. Invalid or extra arguments SHALL leave an editable draft with a diagnostic.
Cancellation, denial and stale targets SHALL leave source and views unchanged.

#### Scenario: Create a function with either spelling

- **WHEN** the reader submits `>create rust.fn reset` or `>system.create rust.fn reset` on an eligible inherent Rust
  impl
- **THEN** the Actions review shows the proposed insertion on the selected impl without asking for the name again
- **AND** the reader can page through the edit and press Esc to cancel
- **AND** the source stays unchanged until the reader approves the preview
- **WHEN** the reader approves
- **THEN** the shared create action inserts `fn reset() {}` once and the outline selects the new child after sync

#### Scenario: Supply only part of a command

- **WHEN** the reader submits `>create` on a parent with several permitted child types
- **THEN** the child type picker opens
- **WHEN** the reader cancels and submits `>create rust.fn` on that parent
- **THEN** the inline draft asks for the missing name

#### Scenario: Rename with or without an argument

- **WHEN** the reader submits `>rust.rename` on an eligible declaration
- **THEN** the browser prompts for the new name
- **WHEN** the reader cancels and submits `>rust.rename calculate`
- **THEN** the browser opens review of the rename to `calculate` without prompting again

#### Scenario: Correct quoted input

- **GIVEN** an applicable command accepts one text argument
- **WHEN** the reader submits an unterminated quoted argument or an extra argument
- **THEN** the bar explains the error and preserves the draft without invoking the command
- **WHEN** the reader corrects the arguments to `"two words"` and submits
- **THEN** the command receives the single value `two words`

#### Scenario: Lose the original selection during completion

- **WHEN** a refresh replaces the target or revokes a grant before the reader submits a command
- **THEN** the browser rejects the stale choice and explains why
- **AND** no command runs on the replacement and no question reaches the agent
