## Context

The source action host already binds writes to a reviewed revision and the plugin’s permissions. Its property writer
expects the target path to survive and its property to take the submitted value. Changing a parameter name can change
its node path. Replacing a body can change its descendants.

## Decisions

Give a format type one optional primary node edit. The tag’s `edit-action` identifies the action and its argument
declares the editor. The guest reports applicable source ranges for the current bytes. The browser builds the draft from
those bytes when a reader opens it. A selected property row continues to use its property action.

Use the current Rust signature syntax to select the identifier or type. Keep the two braces outside a body edit. The
host rescans a candidate, checks the target and surrounding nodes, and returns the resulting path after publication.
Semantic rename across references belongs to TASK-39.
