## Why

TASK-29 gives function parameters their own outline nodes. Readers can select a whole function where clause, but a long
clause can contain several independent constraints.

## What Changes

Show each comma-separated predicate in a function's where clause as a selectable child. Keep compound bounds together
and put a declaration inside a predicate under that predicate.

## Capabilities

### Modified Capabilities

- `rust-format` exposes ordered predicates in function definitions and signatures.

## Impact

The Rust format package, examples and guide gain predicate rows. Node paths of local items inside a function where
clause gain a predicate segment. The change is scoped to functions. Generic parameters, inputs and the single return
annotation keep their existing tags.
