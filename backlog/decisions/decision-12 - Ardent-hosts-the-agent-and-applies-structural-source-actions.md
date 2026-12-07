---
id: decision-12
title: Ardent hosts the agent and applies structural source actions
date: '2026-12-02 16:39'
status: accepted
---
## Context

TASK-30 lets an outline user or script create a Rust function. A node's tags grant the action, the format plugin
describes the arguments and prepares the insertion, and Ardent checks the result before writing. TASK-31 extends that
contract to a hosted agent and to moves and deletions.

## Decision

Ardent hosts the agent. A person working in the outline and an agent working in that project discover and invoke the
same structural actions. The user or agent plans the refactoring, identifies dependent edits and checks the program
afterwards. Ardent owns the source write and the resulting sync.

**Who may write**

Ardent binds the agent session to the open project. It gives the agent tools to read the project, list actions at a node
path and submit a complete action request. The outline calls the same host operations. Ardent resolves node paths, reads
current tag grants and asks the installed format plugin to prepare a candidate. Only the trusted host can publish an
edit on behalf of the agent.

When Ardent calls a model directly, only the tools Ardent supplies can act on the project. If the agent runs local
commands, the host must start them in an OS-enforced environment with read-only access to the project, including its
source, Git metadata, tag assignments, project configuration and plugins. The restriction applies to subprocesses and
every accessible path to the same files. Give the agent separate scratch space and a channel for action requests. Keep
writable project handles and host command execution out of that channel. If the host cannot enforce this boundary, it
must disable local command execution for the agent. A human can still edit the project in an external editor.

**Discover and invoke**

Given a node path, discovery lists the actions its effective tags grant and the active format plugin supports. Each
signature gives the verb and ordered parameters with their names, types, required values and constraints. For a move,
the outline offers eligible sibling positions for reordering and eligible destination parents for reparenting. An agent
can query eligible destinations for the same selection. Discovery reads current state. It never reserves a permission.

Both callers submit a target node path, a verb and the advertised arguments. The host resolves the current selection and
checks the effective grants, format ownership, argument count and values, and the revisions of every affected file. A
request that skips discovery receives the same checks. If the selected node is stale, a destination is invalid or a
grant has been revoked, Ardent reports the reason before writing. The caller can refresh the selection and try again.

**Verbs**

| Verb | Target and parameters | Permitted edit and result after sync |
| --- | --- | --- |
| `create` | Target the parent. `child_type` is a granted type identifier. Pass the plugin's ordered arguments for that type. For `rust.fn`, `name` is one valid Rust function identifier accepted in that parent. | Insert one direct child at the plugin's insertion point. Preserve existing source bytes. Return and select the new node path. |
| `move-node before <sibling node path>` or `move-node after <sibling node path>` | Target the source node. Its move grant permits reordering under its current parent. | Place the complete subtree immediately before or after the named sibling. Return and select its node path after sync. |
| Move to another parent | Target the source node. `destination` is one node path naming a parent in the same project, including an eligible file root. The source must grant move and the destination must grant receipt of this node's type. | Relocate the complete source subtree to the destination's child insertion point, within or across tracked files. Return and select its new node path. |
| `delete` | Target the node to remove. Takes zero arguments. Its tags must grant deletion of the selected subtree. | Remove the node's source extent, including its descendants. Return and select its surviving parent after sync. |

For move and delete, the grant covers the selected subtree as one unit. Ardent must show that scope during discovery. A
format plugin must identify the complete source extent, including attached attributes or documentation, and any
separators required at the affected boundaries. The host validates that the candidate rescans with the requested
structural change and preserves unrelated bytes. Reject a file root as a move or delete target, a destination inside the
moved subtree, and a destination whose format cannot accept the subtree. A grant to create an empty child does not
authorize receipt of an existing subtree. Only a change of parent requires a receipt grant.

For example, on `guide.md#Guide/Usage`, the action `move-node before "guide.md#Guide/Install"` places the Usage section
immediately before Install. A sibling path names the intended neighbor even when it is several positions away. A numeric
index requires the reader to count siblings. A direction alone requires one action per position.

In the outline, the configurable defaults Alt+j and Alt+k move the selected subtree immediately after its next sibling
or before its previous sibling, respectively. A keypress executes the permitted move directly and keeps the moved node
selected after sync. At the corresponding end of the sibling list, the key leaves the source and selection unchanged.
The hosted agent includes the same move and its sibling destination in the plan for approval.

**Cross-file moves and recovery**

A cross-file move is one host action. Prepare and scan both candidate files, check both grants and revisions, and record
enough durable recovery information to identify the original and intended contents before replacing either file.
Serialize Ardent writes. When both replacements have committed, sync the affected files together and return the new node
path. A sync failure after commit reports that the move landed and offers a sync retry.

Two file replacements can be observed separately by an external reader. If interrupted after the first replacement,
Ardent must resolve the pending move before accepting another action or syncing a half-applied move. Finish the pending
replacement when the recorded contents still match. If an external editor changed a file, preserve its work, report the
conflicting paths and keep the recovery record for reconciliation. Distinguish this interruption from a rejected
request, which changes no source.

**Worked examples**

1. **Create.** Select `rust/shift_log.rs#mod log/impl Entry` in the examples project. The outline's Create child command
   and the agent's action list both offer `create rust.fn <name>`. Enter `reset` in the outline or submit
   `create rust.fn reset` to that node path. The host inserts `fn reset() {}` in the inherent implementation. Both
   callers receive the child path ending in `impl Entry/fn reset`.
2. **Move between files.** Suppose `src/engine.rs#fn reset` grants move and the root of `src/control.rs` accepts a
   `rust.fn`. Select the function and choose the destination in the outline, or submit `move` with
   `destination = src/control.rs` on that function. After sync, the function appears at `src/control.rs#fn reset`. A
   caller containing `engine::reset()` still contains those bytes. If Ardent stops after publishing the destination, it
   verifies both files on restart and completes removal from the source if they match the recorded state.
3. **Delete.** With a deletion grant, select `src/control.rs#fn reset` and confirm deletion of that subtree, or submit
   `delete` with no arguments on the same path. The function and its body disappear from the source and outline. Both
   callers receive the parent path `src/control.rs`. An agent supplies a complete request without a terminal prompt.
4. **Denied move.** The source grants move, but the destination only grants `create rust.fn`. The destination picker
   omits it. An agent that submits its path anyway gets a permission error naming the destination. Both source files
   retain their original bytes.

## Consequences

A structural move can leave imports, call sites, visibility or other language relationships in need of repair. The user
or agent decides which changes are needed and uses language tools when appropriate. Every source change made by a hosted
agent still requires a permitted action. If the available actions cannot express a repair, the agent reports the
remaining work to the user.

This decision defines the contract for future implementation. TASK-30's create action is available today. Agent hosting,
move and delete require implementation before callers can use them.
