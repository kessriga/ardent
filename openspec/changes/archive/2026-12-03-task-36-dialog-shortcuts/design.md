## Context

The property editor already resolves navigation through the personal keymap. The action list has its own key handling.

## Goals

Use the property bindings for both lists and make the default shortcuts easy to scan.

## Decisions

Display the first configured key for each direction. All configured aliases remain active. Give the action list three
quarters of the usual project dialog width.

Render plan steps as bullets in execution order. Treat `q` as text in the request and clarification fields. During
execution it hides the window so the approved write and sync can finish.

Use the focused pane’s bottom border for shortcuts so the source cursor and paging keep the full content height. Show
complete hints from left to right while they fit. A modal or text editor supplies its own controls.
