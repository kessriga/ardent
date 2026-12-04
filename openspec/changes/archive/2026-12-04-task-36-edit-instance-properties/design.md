# Write instance properties

## Decisions

The viewer draws editability from the selected property's edit target. A concrete child label supports inspection. The
outline dispatches the child's primary action.

Resolve an unset field against the node's type and assigned tags. On save, recheck its declaration, node anchor, absence
and effective value under the project lock. Store a typed value in the existing tag entry or create an anchored entry
with a unique ID. Preserve sibling fields and the Rust source. An unchanged draft needs no new entry.

The Rust plugin describes visibility where readers inspect its declaration. The plugin also decides whether the selected
node supports a visibility edit.
