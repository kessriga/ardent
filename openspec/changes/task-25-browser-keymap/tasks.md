# Tasks

## 1. Resolve navigation bindings

- [ ] 1.1 Read optional user browser preferences in core and CLI. Test absent settings, a partial remap and both editor
      presets.
- [ ] 1.2 Carry modified key events into the TUI. Resolve bindings per context, report invalid entries and conflicts,
      and render hints from the active map. Test Ctrl+j versus plain j, reuse across panes and the fallback keymap.

## 2. Separate pane focus and layout

- [ ] 2.1 Track three focus targets, the last right pane and the minimized neighbor. Exercise all four focus directions,
      Shift+Tab, missing targets and an unfinished edit.
- [ ] 2.2 Draw labels, borders and active focus. Test both sides of the 60-column threshold, four-row terminals, resize,
      toggling m twice and focusing a minimized pane.

## 3. Navigate trees and source

- [ ] 3.1 Start Explorer directories collapsed. Add Space and z to both trees. Test nested folds, selection fallback,
      refresh and preservation of the open document.
- [ ] 3.2 Wire direct outline relationship actions and property-row j/k. Cover a folded parent, expanded siblings and a
      node with both properties and children.
- [ ] 3.3 Draw and move the read-only cursor with the existing grapheme wrapping. Test wrapped-row and half-page
      motions, clipping, resize, empty passages and position after switching focus or refreshing.

## 4. Edit property values

- [ ] 4.1 Add Vim Normal and Insert modes to the draft. Test insert positions, word boundaries, pending operators, cw
      versus dw, Unicode and empty values.
- [ ] 4.2 Exercise save, cancel, rejected values, read-only rows, suspended drafts and return to the correct pane
      through the normal browser entry point with both presets.

## 5. Document and verify

- [ ] 5.1 Update the reader guide with default bindings, collisions, remapping and a worked example using each preset.
- [ ] 5.2 Run `just check-fast` after each code or input fix. Format changed documentation, read TASK-25 back through
      Backlog and run `openspec validate --all --strict`. Leave full-suite verification for the maintainer under the
      project gate.
