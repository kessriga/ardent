# Design

## Context

`ardent-tui` currently passes only the key code to the property editor and the browser after handling quit in the
terminal loop. That loses the modifier that distinguishes Ctrl+j from `j`. Explorer and Document are the two focus
targets. A document page already owns the selected node, draft and source scroll offset. Its renderer wraps highlighted
source by displayed character. Explorer records collapsed paths and treats other directories as expanded.

## Goals / Non-Goals

Preserve a reader’s place through focus changes, folds, minimization and resize. Keep user preferences separate from
project data. Decision-4 still governs stored views and derived structure. Vim commands act on the existing in-memory
property draft and use its existing validation and save path. This change requires no source writer, plugin interface or
storage migration.

## Decisions

### Resolve key events into actions before dispatch

Keep terminal key decoding and the action map in `ardent-tui`. Pass the complete press or repeat event through to one
resolver. Use the same resolved map to build footer hints. Sending synthetic arrow keys would collapse an expanded node
on `h` and lose the distinction between stepping to a child and expanding in place.

Resolve Ctrl+C, then applicable pane shortcuts, then the active input context (Explorer, Outline nodes, property rows,
Source or value editor). Fixed editor commands own printable text in standard and Insert modes. Reserve quit, save,
cancel and text-entry keys against overlapping overrides in contexts where they are active. Normal-mode pending
operators consume a supported motion or cancel without editing. A focus change clears a pending operator while retaining
the draft, caret and mode.

Read `browser` from user configuration when opening the browser. Put the terminal-independent settings shape in
`ardent-core`, load the personal settings in `ardent-cli`, and validate action names, keys and overlapping bindings
against the compiled defaults in `ardent-tui`. A browser binding diagnostic should allow browsing with defaults. Keep
Git-tracked project settings and scan inputs independent of personal controls. Reopening the browser applies edited
preferences.

Use maps from action names to a key or list of keys in each context. A supplied entry replaces that action’s default
bindings. Accept printable keys, named keys such as Space and Tab, and modified keys such as Ctrl+h and Shift+Tab.
Normalize terminal-equivalent spellings before checking conflicts. Preserve distinct uppercase printable commands for
Vim. The contexts are:

| Context | Actions and examples |
| --- | --- |
| `focus` | `explorer`, `last_right`, `source`, `outline`, and the existing Shift+Tab switch |
| `explorer` | Visible-entry movement, open file or directory, expand, collapse, toggle branch, collapse all |
| `outline` | Visible-node movement, siblings, parent, first child, expand, collapse, toggle branch, collapse all, toggle properties, select property, minimize neighbor |
| `source` | Character and display-row movement, half-page and existing page movement, minimize neighbor |
| `properties` | Previous row, next row and edit selected value |

### Keep focus and layout separate from document state

Extend focus in `ardent-tui` to name the three panes. Remember the last right pane and which neighbor occupies a
minimized row. Opening a different file starts on Outline in the normal split. Visiting Explorer changes neither the
right-hand arrangement nor the open page. Below 60 columns, show Explorer or the full-width right side. Give a minimized
row a title and indicator even though it cannot fit a four-sided border. With only a few rows available, allocate
readable space to focused content before spending it on decoration. A file diagnostic can still occupy the document area
and use the existing paging controls.

### Use the tree and passage coordinates that survive a redraw

In Explorer, track expanded directory paths so new directories start closed. In Outline, use the existing parent links
and sibling traversal. Toggle the branch independently of its inline properties. Collapse-all clears every expansion in
the focused tree, then walks the previous selection’s ancestors to find the nearest visible entry. Moving Explorer’s
cursor never opens a different file.

Keep a source character position relative to the selected passage, a preferred display column and a viewport offset on
the document page in `ardent-tui`. Share the existing wrapped-grapheme layout between rendering and movement. A display
row can begin halfway through a long source line. Moving over a short row should keep the preferred column for the next
long row. A resize remaps the same text position into the new rows. A different passage resets the position. Treat an
empty passage as having no movable cursor. When a validation error occupies the source area, keep its existing
diagnostic paging and retain the underlying source position.

### Extend the current property draft

Keep standard editing on its current path. The Vim preset adds Normal and Insert mode to the same draft in `ardent-tui`.
Start Normal on the first character, handle an empty value as a valid insertion point and keep motions on displayed
character boundaries. For the supported word motions, distinguish whitespace, runs of letters/digits/underscore, and
runs of punctuation. Handle `cw` on a word as change through its end. Reuse the current save request, read-only row
check and rejected-draft handling.

## Risks / Trade-offs

- Some terminals can deliver identical events for a control chord and an editing key. Preserve the delivered Backspace
  and Enter editing actions. Test distinguishable Ctrl+h/Ctrl+j events and document a remap for terminals that cannot
  distinguish them.
- Borders and a minimized row consume space on short terminals. Exercise the existing four-row terminal case alongside
  normal and narrow layouts.
- A cursor indexed by terminal cells alone can drift after a resize or land inside a wide character. Test wrapped
  highlighted Unicode, combining characters, safe control substitutions and an empty passage with the same layout used
  to draw them.

## Migration Plan

Existing user configurations select the built-in keymap and standard editor. The visible startup change is that
directories start collapsed. Keep existing arrows, sibling brackets, Shift+Tab and page keys as default shortcuts.
Document Space and the new focus shortcuts in the reader guide. Removing the optional browser settings restores the
built-in preferences.
