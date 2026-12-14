# Command menu design

## Context

`ardent-tui` currently combines a one-line property picker and a running plugin command in `property_commands::Running`.
Creation and semantic rename start from separate shortcuts. The TASK-33 interface already binds each command to a target
and revision. Backlog decisions 2 and 12 cover sync and host control of structural edits.

## Goals / Non-Goals

Keep selection, discovery and rendering in `ardent-tui`. Use the same command objects from discovery through invocation.
Keep terminal concerns out of `ardent-core` and leave provider rules with their owners.

## Decisions

### Separate choice from execution

Keep pending discovery and the active dropdown in a private `command_menu` module in `ardent-tui`. Reserve the existing
property command runner for the chosen command, prompts and review. Extending its current list of choices through
execution would keep search state alive during prompts and tie node commands to a property writer.

Resolve the target from the active context. Use the selected concrete property in the inline list or property modal.
Never fall back to the node from a group header, declaration inspection or unavailable property. Leave editing keys with
the draft. Keep the underlying cursor, folds and scroll position in place while the menu owns input.

### Discover once per opening

For a property, use `Document::property_commands` and retain the qualified declaration and edit target. For a node,
capture the document, node path, revision and `Document::node_commands` result. Run `SourceActions::available` on the
existing execution service with cancellation, then pass the offers to `NodeCommands::discover`. A synchronous lookup
could block keyboard input while a language server checks rename support.

Release the host before waiting for input. Accept results only for the current request and unchanged target. Esc cancels
the request. Ignore its late successes and failures even if the reader reopens the menu on the same row. Report lookup
failures and empty results in the message bar. A search with no matches keeps the dropdown open.

### Share the browser's dropdown behavior

Use `render::dropdown::draw` at the selected row after drawing the outline or property modal. Respect
`dropdown_visible_rows`. Show the query in the message bar. Reuse the fuzzy scoring in `value_choices` and its
navigation key mapping. Keep indices into the original commands so ranking and duplicate titles cannot change which
command Enter runs. Searching a formatted label alone would lose the link to the original target.

Route menu input before pane shortcuts and before the property runner's modifier checks. This lets Ctrl+j/Ctrl+k move
the highlight and plain letters edit the filter. Add `outline.run_command` alongside `properties.run_command`. Use the
keymap's existing rule for new defaults that overlap personal bindings.

### Dispatch the selected command

Close the dropdown on acceptance. Check the original target and revision again. Hand creation choices to the inline
draft, workspace commands to the argument and preview dialog, and property commands to the existing plugin runner. Use
the selected command to bind arguments and retain the existing checks at preview and approval. Replaying a shortcut
could resolve a different command or resume an unrelated dialog. Keep the direct `r` shortcut's prompt before server
contact and keep `C` read-only.

Keep the Create command with the draft when the reader chooses a child type. A preview can reveal more properties after
the host scans the proposed subtree. Include those fields when validating the next request. The host checks that they
still belong to the same candidate before it writes. While a committed edit needs a sync retry, omit Create from the
menu for that file. The direct shortcut still retries sync.

## Risks / Trade-offs

- A refresh can move rows or replace the target. Recheck identity and applicability before invocation and reject stale
  requests without writing.
- A small terminal can hide a choice. Reuse the dropdown's upward placement and scrolling, and test resize while the
  property modal is open.
- Menu navigation and plugin prompts both consume text. Test the transition with a command that asks for an argument so
  the search query cannot leak into the answer.
