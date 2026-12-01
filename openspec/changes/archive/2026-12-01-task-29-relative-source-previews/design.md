## Context

A node's range can start inside a physical line. The first preview line therefore omits some or all of that line's
indentation. Subsequent lines include their original leading whitespace.

## Decisions

In `ardent-tui`, count the spaces and tabs at the beginning of the first physical line that fall before the range. When
a range starts after other text on that line, that text contributes no indentation. Preserve spaces inside the first
line of the range. File previews start at byte zero.

For a range consisting of a matched pair of delimiters around its contents, a closing delimiter on its own line gives
the group's indentation. This also handles a body or list whose opener follows a deeper continuation line. Apply this
rule to braces, brackets and parentheses irrespective of the plugin. Reuse the existing wrapped-row and cursor layout so
syntax styling uses original byte offsets.
