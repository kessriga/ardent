# Spec Delta

## ADDED Requirements

### Requirement: Repair a saved formula

A failed required or optional calculation SHALL leave the entity, local inputs and formula editable. The Inspector SHALL
identify the cause and the message bar SHALL show a count of detected errors. The browser SHALL use the outline pane to
show errors in the open document. It SHALL preserve the normal outline's folds when the reader dismisses the error
outline. Refresh SHALL clear repaired errors and retain unrelated errors.

#### Scenario: Count invalid stored values

- **GIVEN** an optional stored deadline contains invalid text
- **WHEN** the reader opens the document
- **THEN** the error outline lists that property once with the provider's reason and the editor retains the original
  text
- **AND** making the property required does not count the failure twice

#### Scenario: Show the error count

- **WHEN** the document has 14 errors and the active shortcut is `E`
- **THEN** the message bar shows `E: 14` in red at its right edge
- **AND** the count follows a remapped shortcut and remains visible without the shortcut while a draft blocks it
- **AND** the count disappears when the last error clears

#### Scenario: Keep the count visible while creating a node or choosing a command

- **GIVEN** the open document has three errors
- **WHEN** the reader chooses a node type, enters its name or opens the command menu
- **THEN** the message bar shows `Errors: 3` in red at the right edge when space permits
- **AND** help and menu text use the remaining width
- **WHEN** the reader cancels and returns to the outline
- **THEN** the count shows the active shortcut again

#### Scenario: Inspect a calculation that depends on a failed property

- **GIVEN** `review.total` reads `review.third`, which reads `review.second`, which reads `review.first`
- **AND** `review.first` divides by zero
- **WHEN** the reader opens `review.total` in the Inspector
- **THEN** the first line below the title reports the division by zero
- **AND** the next line shows `via review.third → review.second → review.first`
- **AND** sync reports the cause and path on the first line of the warning, before any source excerpt

#### Scenario: Inspect a required failure

- **GIVEN** one node has two invalid properties, another has a failed invariant and a third has no errors
- **WHEN** the reader presses `E` in the explorer, outline or source pane
- **THEN** the outline pane shows only the first two nodes, folded and in document order
- **AND** the source pane follows the selected node
- **WHEN** the reader unfolds the first node using the usual outline controls
- **THEN** its two invalid properties appear beneath it with their causes
- **WHEN** the reader selects one and presses Enter
- **THEN** the Inspector opens the selected property on that node for repair
- **AND** its cause remains visible even when earlier errors fill the message bar
- **AND** the Inspector shows the cause before any multiline formula excerpt
- **AND** local properties use their stored names such as `self.priority` in diagnostics and the error outline

#### Scenario: Use a personal Enter shortcut in the error outline

- **GIVEN** the reader binds Enter to the next row and `v` to inspection
- **WHEN** the reader unfolds a node in the error outline and presses Enter
- **THEN** the selection moves to the first failed property
- **AND** the hints show Enter for movement and `v` for inspection
- **AND** pressing `v` opens the selected property in the Inspector

#### Scenario: Show error shortcuts in the source pane

- **GIVEN** the error outline is open
- **WHEN** the reader focuses the source pane and shows the hints
- **THEN** the hints show the source pane's shortcuts for inspection and returning to the document
- **AND** the hints omit the unavailable shortcut for toggling properties
- **WHEN** the reader presses `q`
- **THEN** the error outline closes and the ordinary source pane hints return

#### Scenario: Dismiss the error outline

- **WHEN** the reader presses `E` or Esc in the error outline
- **THEN** the ordinary outline returns with its previous selection and folds

#### Scenario: Repair one of two formulas

- **GIVEN** two optional Integer formulas return `node.name` and an independent formula returns 7
- **WHEN** the reader opens the project
- **THEN** the Inspector reports both type errors, shows the independent 7 and offers the writable formulas for editing
- **WHEN** the reader changes one formula to `node.name.size()`, saves and reopens
- **THEN** that property shows the name length and the other error remains visible
- **AND** the repair preserves existing local contributions

#### Scenario: Correct a node-local draft without requirements

- **GIVEN** a node has a local Integer declaration and no local requirements
- **WHEN** the reader tries to save `node.name` as its formula
- **THEN** the editor identifies the incompatible String, saves the editable formula and marks its result invalid
- **WHEN** the reader supplies a valid Integer expression and saves
- **THEN** the new formula takes effect and survives reopening

#### Scenario: Block an edit that relies on a failed calculation

- **GIVEN** a precondition reads a failed optional property through a presence guard
- **WHEN** the reader tries to run the action
- **THEN** Ardent reports the failure and saves nothing, even if the guard permits a genuinely absent value
- **AND** the failed property cannot satisfy a requirement
- **WHEN** the reader repairs the formula and tries the action again
- **THEN** Ardent checks permissions and applicable preconditions again against current inputs

#### Scenario: A rule reads an invalid or ambiguous plugin value

- **WHEN** a rule reads a deadline that the provider cannot decode or that two entries supply
- **THEN** the read fails the rule even if a later operand makes the expression true
- **AND** skipping the read, testing key membership or inspecting the original view entries does not decode the deadline

#### Scenario: Inspect a project declaration error

- **WHEN** an unused project tag has an invalid rule
- **THEN** the error outline identifies its owner and cause even without an affected node
- **WHEN** the reader inspects the project section or a single declaration
- **THEN** the text viewer shows the full messages for that selection and wraps long lines
- **AND** Esc returns to the same row of the error outline

#### Scenario: Keep project errors consistent across formats

- **GIVEN** a project uses Rust and Markdown and an unused tag has an invalid computed property and precondition
- **WHEN** the reader switches from a Markdown file to a Rust file
- **THEN** the project section keeps both errors reported by sync and counts each once
- **AND** Markdown functions remain available for checking Markdown declarations
- **WHEN** the reader repairs one declaration
- **THEN** the project section and count retain only the other failure

## RENAMED Requirements

- FROM: `### Requirement: Complete requirements before assigning a tag`
- TO: `### Requirement: Report missing values after tag assignment`
- FROM: `### Requirement: Initialize missing values when a tag gains a requirement`
- TO: `### Requirement: Preserve node values when a tag gains a requirement`

## MODIFIED Requirements

### Requirement: Edit a project property declaration

The property viewer SHALL let readers edit the name, description, inline visibility, empty visibility, fixed choices and
formula of properties declared in project configuration or directly on a node. Reference properties SHALL also offer a
target-tag setting. Editing an inherited declaration SHALL update its owner. A final owner SHALL still permit changes to
these settings. The property editor SHALL omit the former required flag.

#### Scenario: Rename a property

- **WHEN** a reader edits the name of a project or node-local declaration and saves a valid unused name
- **THEN** the viewer follows the renamed declaration and existing values and ownership markers keep their meaning after
  reopening
- **AND** a name collision preserves both declarations and their values

#### Scenario: A rename leaves a failing rule

- **WHEN** a valid new name causes an invariant to fail
- **THEN** the viewer follows the renamed declaration and shows the failure on its receiver

#### Scenario: Change inheritance from a function

- **GIVEN** `review.priority` is optional, has the prototype value 3 and two functions carry `review`
- **WHEN** a reader inspects that declaration from either function and clears its `formula` row
- **THEN** functions without a local value show an empty priority and a function's own priority remains visible
- **AND** the review tag retains its value of 3 and restoring the formula reconnects the inheritors

#### Scenario: Change restrictions on a node-local Reference

- **WHEN** a reader edits the target tag on a node's own Reference property
- **THEN** saving updates that declaration and subsequent pickers use the new restrictions
- **AND** a restriction that excludes a saved value produces an error and preserves the previous declaration
- **AND** a scan failure in a saved target’s source preserves the declaration and identifies the file to fix
- **AND** clearing the restriction restores unrestricted choices for that setting

#### Scenario: Open a document with a Reference property

- **WHEN** the reader opens a document or inspects a Reference property
- **THEN** the browser defers loading eligible targets until the reader opens the picker
- **AND** further reference edits in the same document snapshot reuse the target catalog

#### Scenario: Inspect fixed choices

- **WHEN** a reader presses `a` on `allowed-values` for a project or node-local declaration, enters a typed choice and
  saves
- **THEN** the picker immediately offers the new choice in order and still offers it after reopening

### Requirement: Report missing values after tag assignment

Assigning a tag SHALL ask no domain questions.

#### Scenario: Assign a recurring tag

- **WHEN** the due date is missing
- **THEN** the tag remains assigned and the reader sees a missing date

#### Scenario: Assign recurrence to an existing task

- **WHEN** the reader assigns `#task.recurring` to a task with no date or explicit default
- **THEN** the assignment persists and the error outline identifies the missing date

### Requirement: Preserve node values when a tag gains a requirement

Adding a requirement SHALL change only the declaration.

#### Scenario: Require a property with a default

- **WHEN** 100 nodes lack the property
- **THEN** the reader sees the unsatisfied requirements and no node receives a local value

#### Scenario: Initialize a hundred issues

- **GIVEN** 100 issues lack priority and another two have valid local and inherited priorities
- **WHEN** the reader requires priority with a valid default of 5
- **THEN** Ardent writes only the declaration, reports 100 missing priorities and leaves both existing values untouched

#### Scenario: Resolve one missing value across several files

- **GIVEN** a required priority would exclude its intrinsic zero and no explicit default exists
- **WHEN** the reader adds the requirement across several files
- **THEN** the edit changes only the declaration and each affected node reports a missing priority without receiving a
  zero

### Requirement: Assign or create a tag inline

With a node selected in the source outline, `t` SHALL open a tag name field on that node. The field SHALL accept a
qualified name with or without a leading `#`. Enter on an existing choice SHALL append the tag and refresh the outline.
Missing property values SHALL appear in the error outline. A valid unused name SHALL offer creation even when longer
names match.

#### Scenario: Assign an existing tag

- **WHEN** the reader presses `t`, types `#review` and accepts the existing `#review` on a node carrying `#urgent`
- **THEN** the outline immediately shows both tags in assignment order, the node retains its base, and reopening
  restores both tags
- **AND** pressing `t` on a tag reference in the property viewer still opens its definition

#### Scenario: Create a shorter name inline

- **GIVEN** `#reviewer` exists and `#review` does not
- **WHEN** the reader types `review`
- **THEN** the first, selected choice is `Create #review`, followed by `#reviewer`
- **WHEN** the reader chooses creation
- **THEN** the required base field initially selects `#system.tag`. Enter accepts it, or the reader can select any
  existing tag
- **AND** the reader can finish the draft without supplying any domain properties
- **WHEN** the reader completes the draft
- **THEN** the new tag and its assignment appear immediately and survive reopening
- **AND** cancelling before submission leaves both the catalog and the node as they were

### Requirement: Choose a constrained value

When editing a writable property or supplying a creation field, the browser SHALL offer a keyboard dropdown for Boolean
values, Tag references and nonempty fixed choices. The current value SHALL be selected if it is offered. Unrestricted
text fields SHALL keep the text editor. These dropdowns SHALL use the same borderless menu as the child-type field.

#### Scenario: Select a Boolean or Tag value

- **WHEN** the reader edits a Boolean property without a restriction
- **THEN** the dropdown offers `false` and `true`
- **AND** a Tag property without a restriction offers the known tag IDs
- **AND** a nonempty fixed list restricts choices in declaration order. An empty fixed list uses the ordinary editor or
  eligible Tag choices
- **AND** inspecting `system.root.tags` shows `List<Tag>` and `allowed-values: []`. The picker offers current tags,
  including newly declared ones
- **AND** an empty String in the choices remains selectable on a required property. Saving it reports the unmet
  requirement
- **AND** an unset constrained String has a blank value inline and in the viewer. Editing it shows its choices. Saving a
  permitted empty String displays `(empty)` after saving and reopening
- **AND** Enter accepts the highlighted option and Esc cancels the draft without writing

### Requirement: Unset a selected property value

The browser SHALL expose `@unset-value`, bound by default to `x` on a property row in the property viewer and inline. It
SHALL clear a writable local contribution through its owning writer without applying a default. The action SHALL be
unavailable for read-only properties and where the writer cannot represent absence. The declaration SHALL remain
available for another edit.

#### Scenario: Use a type default

- **GIVEN** an optional Integer has no explicit default and its intrinsic default is zero
- **WHEN** a reader presses `x` on a saved priority of 3
- **THEN** the priority becomes unset and the writer stores no zero
- **WHEN** the reader explicitly saves zero
- **THEN** the priority shows zero after reopening

#### Scenario: Clear a constrained priority

- **GIVEN** an optional priority permits 1 through 10, defaults to 5 and holds 3
- **WHEN** the reader presses `x` in the viewer or inline and reopens the project
- **THEN** the priority is unset and the declaration still has its range and default

#### Scenario: Unset a scalar or list

- **WHEN** a reader unsets an inherited optional integer inline, reopens the viewer and inspects the property
- **THEN** the node has no value and its prototype retains its original value
- **WHEN** a reader clears an optional replacement list that contains items
- **THEN** the list is unset and an explicitly saved empty list still displays as `[]`
- **WHEN** the reader unsets the optional fixed choices on a required String property
- **THEN** the property still requires a String and accepts a previously unlisted String
- **WHEN** the reader clears the required String itself
- **THEN** the property stays unset on reopen and Ardent reports the missing value
- **AND** a read-only computed row still offers no clear action

#### Scenario: Restore visibility

- **WHEN** a reader presses `x` on an optional `show-when-empty` setting with value false
- **THEN** the writer clears the setting without saving an explicit true
- **AND** the browser still follows the visibility rules for a missing setting

#### Scenario: Clear a stored deadline

- **WHEN** the reader presses `x` on a writable Markdown deadline
- **THEN** the supplying view entry loses its deadline field and keeps its identity and unrelated data
- **AND** the Markdown source stays intact and entering an empty date in the ordinary editor still fails

#### Scenario: Reject a stale clear

- **WHEN** another session changes the selected value or removes write permission before the clear
- **THEN** Ardent rejects the edit and preserves the current data

#### Scenario: Clear a tag color and retain required settings

- **WHEN** a reader unsets the color of a project tag and reopens the viewer
- **THEN** its labels use the existing uncolored style and its color row accepts another edit
- **WHEN** the selected setting is an argument’s `required`, a property’s `inline` or an action’s `enabled`
- **THEN** its Boolean value is required and the unset action is unavailable

### Requirement: Edit local rules in the Inspector

Readers SHALL be able to create, inspect, edit and delete project rules on their writable owners, including new
preconditions on inherited actions. Ardent SHALL validate the structure, owner and identity of the rule before saving.
It SHALL preserve an invalid project expression for repair. A failed invariant SHALL report a diagnostic. An invalid
precondition SHALL block its action. Canceling or a stale draft SHALL preserve the previous declarations and values.

#### Scenario: Create and revise an invariant

- **WHEN** a reader appends a local invariant, supplies its name, formula and message and saves
- **THEN** reopening the owner shows the rule and inheritors show its origin
- **WHEN** the reader edits the name, description, message or formula and saves a valid change
- **THEN** all affected Inspectors reflect the revised rule after refresh and reopen

#### Scenario: Strengthen a plugin action locally

- **WHEN** a reader adds a precondition to an inherited action on a project tag and the condition is false today
- **THEN** the valid declaration saves and the Inspector explains why the action is unavailable
- **WHEN** the reader removes that local rule and reopens the project
- **THEN** the original action, grantors and provider checks remain intact

#### Scenario: Refuse unsafe edits

- **WHEN** the reader submits a duplicate rule name on the same owner and action
- **THEN** the Inspector preserves the original declaration and leaves the draft correctable
- **WHEN** a saved invariant fails on a descendant in another file
- **THEN** Ardent reports the failure on the descendant and keeps the rule editable

#### Scenario: Another writer changed the rule

- **WHEN** the owner changes after the reader opens a rule for editing or deletion
- **THEN** the Inspector reports a stale draft and preserves the other writer's change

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

- **WHEN** the reader types `>create rust.fn --name reset` in the Ask agent input and submits it
- **THEN** the agent receives the literal text and the browser invokes no command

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

- **WHEN** the reader removes the leading `>` from `>create rust.fn --name reset` and submits the draft with an agent
  ready
- **THEN** the agent receives `create rust.fn --name reset` as a question and no command runs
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

- **WHEN** the reader submits `>create rust.fn --name reset` on a read-only date whose owner permits creation
- **THEN** the bar reports that Create is unavailable on the property and keeps the text for correction
- **AND** the source, views and agent transcript remain unchanged

### Requirement: Complete the token at the cursor

The message bar SHALL suggest applicable commands, permitted child types, unused format flags and declared choices
directly above the input. Command titles and IDs SHALL use the menu’s two left-aligned columns. Tab SHALL insert the
selected completion without submitting or changing other tokens. In a question or empty draft Tab SHALL retain its
conversation shortcut. Discovery SHALL allow editing, resize and cancellation. Obsolete results SHALL have no effect.

#### Scenario: Align commands above the input

- **WHEN** the reader types `>` on a date that offers Next date and Previous date
- **THEN** both titles start in the same column and both qualified IDs start in the same column
- **AND** the last suggestion sits immediately above the input

#### Scenario: Complete a child type

- **GIVEN** the selected impl permits functions and excludes structs
- **WHEN** the reader types `>create rust.f --name reset` and places the cursor after `rust.f`
- **THEN** completion offers `rust.fn` and omits `rust.struct`
- **WHEN** the reader accepts `rust.fn` with Tab
- **THEN** the line reads `>create rust.fn --name reset` and no preview or write has occurred

#### Scenario: Complete either side of a quoted creation flag

- **WHEN** the reader presses Tab just before `=` in `--dec="Result<u32, E>"` or `"--dec=Result<u32, E>"`
- **THEN** the command bar replaces `--dec` with `--declared-type` and preserves the value and surrounding arguments
- **WHEN** the reader completes a declared value after `=` in a quoted assignment
- **THEN** the flag keeps its name and the completed value parses as one argument

#### Scenario: Complete a declared value while an agent request is pending

- **GIVEN** an applicable command declares a choice between `draft` and `ready for review`
- **WHEN** the reader selects `ready for review` with Tab in the command line
- **THEN** the bar inserts it as one argument and leaves the pending agent request untouched

#### Scenario: Cancel a lookup

- **WHEN** the reader resizes the terminal during discovery and presses Esc
- **THEN** the browser redraws and returns to the same selection, folds and scroll position
- **AND** a late result cannot reopen the bar, run anything or replace a newer draft

### Requirement: Supply command arguments and review edits

The browser SHALL accept whitespace-separated arguments and double-quoted strings containing spaces. After a creation
child type it SHALL accept only named flags. It SHALL keep supplied values, collect missing values through the command's
existing interactions and preserve all validation and approval checks. Invalid or extra arguments SHALL leave an
editable draft with a diagnostic. Cancellation, denial and stale targets SHALL leave source and views unchanged.

#### Scenario: Create a function with either spelling

- **WHEN** the reader submits `>create rust.fn --name reset` or `>system.create rust.fn --name reset` on an eligible
  inherent Rust impl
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

#### Scenario: Correct a stored value after supplying a missing format input

- **WHEN** the reader submits `>create rust.field --name items --priority bad` and enters `u32` at the type prompt
- **THEN** the command bar shows the error and restores the editable flags including `--declared-type u32`
- **WHEN** the reader corrects the priority and submits the command
- **THEN** the browser shows the proposed edit and waits for approval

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
