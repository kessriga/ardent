# Drawing tree connectors

## Context

The terminal browser already reserves two cells per level in most rows. Explorer stores a depth for each entry. Outline
hides empty nodes and groups Settings by provider. It inserts inline properties and drafts among node rows. The
Inspector, action list and review each build their own rows. A review row can span several terminal lines.

## Goals / Non-Goals

Share the drawing rule in `ardent-tui` while keeping each tree responsible for its own order, visibility and selection.
Keep terminal details out of `ardent-core`. No new tree model, persistent state or dependency is needed.

## Decisions

### Determine siblings in display order

A row has a later sibling if the first row after its displayed subtree has the same depth. A deeper row belongs to the
subtree. A shallower row ends the sibling group. Apply this rule before scrolling or wrapping. Looking only at the next
line would give an expanded branch the wrong connector.

- For Explorer, compare each visible entry and its ancestors with the last child in each parent’s sorted directory
  listing. This includes siblings below the screen without scanning every unfolded entry on each redraw.
- For Outline, reuse the visible sibling lookup in `tree.rs` that skips hidden nodes. Respect the displayed root in
  Settings. This avoids collecting the entire outline just to draw a page.
- In `render.rs`, count inline properties and indented drafts at their displayed positions. The last inline property
  gets an arm if a visible child follows and an elbow when the reader folds those children. Treat nested property fields
  as children of their property. A top-level separator adds no depth.
- For Inspector rows and visible actions, track the most recent row at each depth. A new sibling marks the preceding one
  as having a successor. Discard deeper entries on ascent.
- In `project_dialog/review.rs`, determine siblings among the unfolded steps, details, arguments, files, targets and
  fields. Use one position per logical row even when several lines carry its text.

### Replace the blank indent with a styled prefix

Use one private renderer in `ardent-tui` under `render`. For each ancestor level, emit a vertical line and a space if a
sibling follows, or two spaces otherwise. Use the innermost pair for the row’s arm or elbow. For continuation lines,
replace that pair with a vertical line and a space or two spaces by the same sibling rule. Keep the ancestry of rows
above the screen when drawing the first visible line.

Respect the caller’s indentation limit. Keep the innermost complete pairs and pad any odd cell on the left. Style only
the connectors with the subdued color already used for Inspector separators. Preserve the list’s selection column, label
colors, error indicators and fold markers. Drawing lines over the final screen could overwrite text when a reader
scrolls an editor horizontally.

### Keep decoration separate from content

Reserve indentation once when wrapping action and review text. Measure it in terminal cells. The current review wrapper
subtracts the byte length of a string of spaces, which would count `├─` as six cells instead of two. Give continuation
lines their own prefix even if the page begins mid-row. Keep byte offsets for slicing styled text.

Keep guides out of editable strings, cached property values and review transcripts. A sibling appearing or disappearing
must not reset a reader’s position in a long value. In the Inspector, reserve space for the cursor, a wide character and
the paging ellipsis before drawing guides. Align dropdowns with the displayed value, counting the `*` on required
fields.

## Risks / Trade-offs

- **Pane borders and guides share `│`.** Some tests in `crates/ardent-cli/tests/browse.rs` split at every occurrence.
  Read the pane by its boundaries and check the cursor, connectors and label separately.
- **A wrapped row can change the page break.** Reserving indentation on continuation lines leaves less room for text.
  Test paging with wide characters and keep the selected row highlighted across the break.
- **A narrow pane can hide ancestry.** Keep the nearest connection and the existing label position. Restore the full
  prefix when the pane widens.
