# Message bar design

## Context

The browser currently routes `:` through `outline.compose_agent`. The editor lives in the agent conversation code and
opens only when the browser has an agent. The command menu already resolves commands for nodes and properties.
`ardent-core` binds positional values for Create and workspace commands. Property commands currently take either a
complete argument list or a prompt for every argument.

Backlog decision-2 makes the source authoritative across sync. Decision-12 keeps the host responsible for grants, review
and publication. The [proposal](proposal.md) changes how readers start these operations.

## Goals / Non-Goals

Keep one editor for the message bar and one path from a discovered command to its existing interaction. Keep input
syntax in `ardent-tui`. Leave `ardent-core` independent of the terminal and plugin runtime. Preserve the command
interface for direct callers, including rejection of incomplete direct requests. Leave single-file browsing, catalog
inspection and active value editors alone.

## Decisions

### Route the draft before consulting the agent

In `ardent-tui`, move message bar input out of the agent-only path. Reuse the text field, cursor, status area and
terminal input mode. Keep `outline.compose_agent` so personal bindings continue to work. Add the same action to
`properties` with the usual precedence for existing bindings. Show what the configured keys do in the pane hints.

Recompute the destination on every edit, including paste and deletion. A separate mode toggled by the first keystroke
could send pasted commands to the agent. Reserve the first nonblank `>` even during incomplete input. Keep the opening
shortcut outside the text. In a command draft Tab completes. In other drafts it can reopen Ask agent without losing the
cursor. Show the appropriate hint even when an agent request is pending. Keep modal input literal.

### Share discovery and retain the original selection

Use the menu's selection rules in `ardent-tui`. Capture the file, node path, revision and any concrete property identity
on entry to command input. Resolve an inline or modal row through its owning node and qualified declaration. A group
header, nested inspection or property without an applicable command cannot act as a shortcut to the owner.

Share the menu's cancellable node lookup, sync-retry exclusions and property lookup. Use the resolved command objects
for completion and invocation. The read-only Commands catalog also lists unavailable entries, so using it for lookup
could offer a command that cannot run. Keep discovery separate from filtering. Discard obsolete results on cancellation,
a target change or a switch back to text. Recheck the selection and command before dispatch. If the target changed,
report the failure and require a fresh selection. Never repeat a pending Enter on a later result.

### Complete tokens and resolve exact names

Keep a small parser in a private `ardent-tui` message bar module. Read the command name after `>` and optional
whitespace. Split arguments on whitespace outside double quotes. Inside quotes, accept `\"` and `\\` for a literal quote
and backslash. Preserve empty quoted strings. Keep token ranges so completion can replace one token at the cursor and
quote a value containing spaces. Permit unfinished input during editing and diagnose it on submission. Shell expansion
would give ordinary text a second meaning.

Anchor the dropdown directly above the input. Use the command menu's title and ID columns, row limit and navigation
keys. A bare `>` lists applicable commands. Offer permitted child types and the selected signature's declared choices as
the reader types arguments. Tab inserts the highlighted choice, using the qualified ID for a command. Enter resolves the
typed ID exactly, including case. A short name must match the final segment of one applicable ID. Enter on an incomplete
name like `>creat` leaves the line and dropdown unchanged. Fuzzy ranking helps discovery but cannot decide which command
to run.

### Supply values to existing interactions

Extend the menu's dispatch in `ardent-tui` to accept supplied arguments. Keep the same command, target and revision
through prompts and review. Replaying shortcuts could lose the selection or re-run discovery on a different target.

- For Create, reuse the child picker when the type is missing. Bind the supplied child and values through
  `Command::request`. When the reader supplies values, `CreateSignature::scope` binds them to the parent, revision and
  child declaration. The CLI checks that same scope against a fresh offer. Let the inline draft collect outstanding
  fields, including those discovered during preview. Every complete Create request becomes one step in the same Actions
  review as Rename. Use the same foldable outline, text viewer, approval keys and resize checks for every entry point.
  Keep the request and digest on the draft so approval rechecks the original command and revision. The existing Create
  worker selects the new child and handles a failed sync.
- For workspace commands, seed the existing argument editor and ask only for outstanding inputs. A complete rename goes
  to the workspace preview.
- For property commands, validate the supplied prefix against the selected signature, prompt for remaining arguments and
  validate the complete list before calling the provider. Keep direct invocation strict.

Keep the text for correction after input or permission errors. Preserve the existing prompt, rejection and approval
rules once an interaction starts. Completion and submission cannot approve a preview. If an edit commits but sync fails,
follow the existing recovery path so a retry cannot publish it twice.

### Carry property identity through the conversation

For a fresh question, use the selection at submission. Resolve the qualified declaration independently of write
permissions. In `ardent-tui`, carry the optional property with the node in `AgentRequest` and `ConversationTurn`. Use
both for labels, changes of target and pending notices. Keep the current node-only label when there is no property.
Preserve the target for modal follow-ups and clarifications, including when the reader browses elsewhere.

In `ardent-cli`, keep `selected_node` and history targets as node paths. Pass the qualified property separately on the
current request and relevant history turns. A combined display string would break node lookup and obscure which property
the reader meant. The selection conveys identity only. It grants no additional read or write access.

## Risks / Trade-offs

- A typo could disclose command text to the agent. Route by prefix before lookup and test that failures send no turn.
- Refresh can replace a row during discovery or approval. Check identity, revisions and permissions at the existing
  boundaries and ignore late results.
- A narrow terminal can hide the insertion point or a diagnostic. Retain the bar's separate diagnostic area and test
  resize while completing a long argument.

## Migration Plan

Existing keymaps continue to work. Document the new meaning of leading `>` and the literal input in Ask agent. The added
property context lives only in the current session. No project data migration is needed.
