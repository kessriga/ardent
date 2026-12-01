# Rust format plugin

Expand a function to see `generic-params`, `params`, `return`, `where` and `body`, in source order. The first two groups
contain the individual generic parameters and inputs. Items declared in a where clause appear under `where`. Items
declared in the body appear under `body`. Each part previews its written source, including delimiters and the return
arrow. An omitted part has an empty preview. For `fn ping() {}`, `params` previews `()` and `body` previews `{}`.

Both extension permissions on `rust.fn` are false. A project can add a child or a property to a function through an
additional tag.

## Parser limitation

This component uses tree-sitter-rust 0.24.2. Its grammar rejects Rust 2024 items marked `safe` inside an `unsafe extern`
block, including the valid declaration `unsafe extern "C" { pub safe fn f(); }`.

When the grammar rejects a file, `ardent sync` reports its path, line and character column. Sync keeps its last good
structure, continues with other files and exits with status 1. A file that has never parsed successfully has no
structure.
