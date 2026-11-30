# Proposal

## Why

TASK-25 lets a reader move from an outline node into its source, inspect a passage and return to an unfinished property
edit by keyboard. Today the browser treats the outline and source as one focus target, hard-codes its keys and opens
every directory on startup.

## What Changes

- Give Explorer, Outline and Source independent focus, labels and borders. Use Ctrl+h/j/k/l to move between them. In
  Outline or Source, `m` reduces its neighbor to one labeled row.
- **BREAKING** Explorer directories start collapsed. Space toggles one branch and `z` collapses the focused tree. In
  Outline, `h`/`l` select parent/first child and `j`/`k` select siblings.
- Give Source a read-only cursor with character, wrapped-row and half-page movement. Use `j`/`k` for property rows as
  well.
- Read personal navigation bindings and an optional Vim property editor preset from user configuration. Standard editing
  remains the default.

## Capabilities

### New Capabilities

### Modified Capabilities

- `outline-browser` covers focus, folding, reading position, property editing and hints for the active bindings.
- `ardent-layout` defines the optional browser settings in the existing user configuration file.

## Impact

The changes reach configuration loading in `ardent-core`, browser setup in `ardent-cli`, and input, layout and rendering
in `ardent-tui`. The reader guide will document the defaults and a working remap. Source editing, custom mappings inside
value editors and general Vim emulation are outside TASK-25.
