## Context

The Rust scanner provides the exact source range from opening to closing brace. The Source pane already lays out
graphemes as wrapped rows and uses their byte offsets for syntax colors and cursor movement.

## Decisions

In `ardent-tui`, take the base indentation from the closing brace when it occupies its own line. This also handles a
function whose attributes and signature have different indentation. When the closing brace shares a line with code, use
the opening line's leading whitespace. Skip up to the base indentation after each physical newline before wrapping the
next line. Keep each displayed row's byte offset in the original passage for syntax colors and cursor movement. Treat a
tab as one displayed cell, following the Source pane's existing convention.
