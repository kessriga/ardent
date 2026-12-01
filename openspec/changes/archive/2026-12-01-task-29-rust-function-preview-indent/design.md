## Context

The source range of a Rust function starts at its first token. Outer attributes and documentation comments can be part
of the range. On the first line, the indentation before that token is already outside the preview.

## Decisions

In `ardent-tui`, take the base indentation for `rust.fn` from the leading spaces and tabs on its first source line. Use
the existing row layout to omit up to that much indentation from later lines. This applies to definitions and trait
method signatures and keeps wrapping, cursor positions and highlighting tied to the same source bytes.
