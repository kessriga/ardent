# Ardent agent guide

Ardent is a Rust terminal outliner that derives a tree of nodes from structured source files (Markdown, Rust, HTML) and
attaches views to those nodes. Read [AOM.md](AOM.md) for the Ardent Object Model. Use its definitions when discussing
entities, inheritance, formulas, actions and commands. Check the specs for current behavior where the model differs.

Read `README.md` for the idea and the glossary. Use the glossary terms exactly: *node*, *outline*, *node path*,
*fingerprint*, *structure*, *sync*, *view*, *view entry*, *anchor*, *reference*, *backlink*, *format plugin*,
*view plugin*.

## Sources of truth

| Question                                        | Look in                                    |
| ----------------------------------------------- | ------------------------------------------ |
| What are the outliner and view terms?           | `README.md`                                |
| What do the object model terms mean?            | [AOM.md](AOM.md)                           |
| What work exists, and what is its status?       | Backlog tasks and milestones (`backlog`)   |
| What did we decide, and why?                    | Backlog decisions (`backlog decision list`) |
| What did a spike or research find?              | Backlog docs (`backlog doc list`)          |
| How must the system behave?                     | `openspec/specs/`                          |
| What behavior change is in flight?              | `openspec/changes/`                        |

## The design is open

Milestone M0 holds spikes for the core design questions: anchors, sync, the `.ardent/` layout, and plugins. Before you
build anything that depends on one of these questions, find the accepted Backlog decision for it. If no decision exists,
stop and ask me. Do not settle a core design question inside implementation code.

## Workflow

1. Pick a Backlog task and follow the Backlog guides below.
2. For a **spike**, the output is a Backlog decision record, and a Backlog doc when the research is long. Keep throwaway
   prototype code out of `crates/`.
3. For a task that changes behavior, a CLI command, or an on-disk format, create an OpenSpec change named
   `task-<n>-<slug>` with `/opsx:propose`, and add it to the task with `--ref`. Implement with `/opsx:apply`. Archive
   the change with `/opsx:archive` in the same PR as the code.
4. For a refactor, a fix that keeps the specified behavior, or a chore, skip OpenSpec.

## Code layout

- `crates/ardent-model`: reusable prototype traversal, typed values and declaration resolution. See the
  [standalone example](crates/ardent-model/examples/ticket.rs).
- `crates/ardent-core`: the document model and adapters. No terminal, file-watching, or plugin-runtime dependencies.
- `crates/ardent-format`: the Wasmtime host. It verifies installed packages and validates scan results.
- `crates/ardent-eval`: in-memory property resolution, formula evaluation and rule checks for supplied node and tag
  inputs.
- `guests/`: the shared tree-sitter query engine and the Markdown and Rust components. When changing guests, follow
  `guests/README.md` to run their tests and rebuild the release packages in `plugins/`.
- `crates/ardent-tui`: keyboard navigation and terminal rendering. It receives outlines and source bytes from the CLI.
- `crates/ardent-cli`: the `ardent` binary. It owns project discovery, sync, and file watching.
- `ardent-core` depends on `ardent-model`, which has no Ardent dependencies. The CLI uses `ardent-core` directly and
  through `ardent-eval`, `ardent-format` and `ardent-tui`. Keep discovery and terminal dependencies out of
  `ardent-eval`.
- Workspace lints deny `unwrap`, `panic!`, and `unsafe`. Return typed errors from library crates.

## Property and action declarations

Define host-owned property and action values only on `#system.root`, `#system.node`, `#system.action`,
`#system.command`, `#system.property`, `#system.argument`, `#system.type`, `#system.rule` and `#system.tag`. Plugins and
project configuration supply all other domain values. Resolve each entity through its `base` and every entry in `tags`,
transitively. Derive a property's base from the `property-base` of its `type` entity. Keep provider-specific behavior in
the plugin. Render the resolved declarations and values in the inspector. Never synthesize per-type values there. Keep
defaults, action membership and permitted child types in their owner's declarations.

Declare commands on the provider's prototype through `⁘system.root.commands`. Keep command references (`>`) separate
from action grants (`@`). Recheck the underlying action before writing. Use `Formula` for pure CEL and `Operation` for a
single action call. See [the guest guide](guests/README.md) for the interaction contract.

Give each domain decision one owning module. Express its result as a type that only the owner can construct. Consumers
may select, format and present that result. They must preserve its identity and meaning and never reconstruct the
decision from lower-level inputs. Keep declarations separate from live data. Load live data only for an operation that
needs it.

**Ardent supplies the environment. CEL evaluates the expression. Ardent observes the execution.** No Ardent-specific
analysis of expression structure may determine which runtime values are available. Let CEL select the variables and map
keys it uses. Schedule calculations from actual reads. Preserve CEL text on rename, validate the proposed project and
report newly reached errors. Verify that deferred reads give the same result or error as complete maps within the
execution limits.

Preserve a failed calculation as an error on the property. Keep its formula editable and keep independent results
available. Preparing, transferring or caching a value never counts as reading it. Only the operation that CEL executes
determines which data to load and observe. Every executed read, including a collection operation, must preserve the
identity of each dependency and report provider failures that affect the read. Every failed effective value retains its
identity and cause across evaluation, rule checks and presentation, regardless of how the value was supplied. Keep the
original cause separate from the path of properties that led to it. Show the cause first in the Inspector. Keep the
document's error count visible in every message bar mode when space permits.

Define each Ardent operation's accepted inputs, result type and behavior in one contract. Use that contract for checking
and execution, regardless of the number of operands. Preserve runtime identity through indexing, aliases and
collections. Keep internal entry IDs out of CEL map keys. A local property's short name and `self`-qualified name must
identify the same dependency when both resolve to that property. Node functions require a node. Only the current
property's contribution can supply `replace` or `union`. Matching field names never establish identity.

Each logical input has one owner and one accounting state per evaluation. A completed map owns its values and dependency
metadata. Transfer each value once per key and record the map's full set of dependencies once. For the same executed
reads, changing the order of membership checks, lookups and whole-map reads must preserve results, errors, dependencies
and input cost. Charge execution fuel for every transfer and operation.

Save authorized changes that the writer can represent safely. Report failed invariants and missing or invalid effective
values on the resulting entities. Ask only for inputs an action or format needs to construct the result. Never infer
questions from a formula or fill existing nodes when a requirement changes. Check permissions and preconditions against
current inputs. A broken precondition prevents its action.

Bind partial creation previews to the source, format, catalog and parent tags. Check supplied format inputs before
asking for missing ones. Resolve stored flags against the scanned nodes and their writable declarations, including
optional properties. Use the checked values for publication. Keep live reference choices out of the revision for stored
properties. Look up targets when listing choices or checking a supplied reference. Bind every creation approval to the
tag view revision, even when the caller supplied only format inputs.

Record each input that can affect publication when the action reads it. Carry its identity and revision, including
absence, in the prepared change. Review and execution must use those observations directly. Recheck them under lock
before the first write. The publisher consumes a validated change once. A stale outline alone cannot establish that a
tag assignment lost its owner. Check the current source.

Treat replacing a source view, deleting it and clearing a move receipt as separate decisions. At each step, finish
expensive reads under lock, then recheck the file identities and revisions that authorize that step, including absence,
immediately before changing disk. Repeat the check before a fallback rename. If a check fails, keep the receipt and
preserve the conflicting edits. Name a moving entry only when the receipt identifies it.

Bind `self` to the current node in a declaration lookup. Resolve a map key such as `self.priority` on the node that
supplies that map, including a child or descendant. Keep the proposed property separate from the receiver’s existing
values. Parse action inputs at the boundary. Pass each accepted value and its type to the rule and the writer. Preserve
entity identity through CEL evaluation. Passing a reference through a collection preserves its identity. Only the
operation that uses the reference determines which fields to request. Compare named declarations by type and qualified
name alone for equality and list membership, even in lists that mix declaration kinds. These comparisons must neither
request nor read the declarations' property values. Never infer the type again from display text.

## Verification gate

Choose checks from the full task diff, including uncommitted changes. This rule also applies to older Backlog tasks
whose checklists list Cargo commands unconditionally.

- During implementation and review, run only `just check-fast` after a code change or a change to build, runtime, or
  test inputs. This includes the last fix in a review round. Inputs include manifests, lockfiles, plugin packages,
  fixtures, and examples that tests read.
- Time every `just check-fast` run from start to finish, including compilation. Keep it under 10 minutes. If a run takes
  10 minutes or longer, use the timings to choose which slow, overlapping cases to leave to `just check`. Keep
  regressions for the current task and representative checks for each affected workflow. Update the fast recipe, rerun
  it, and report the elapsed time and what you excluded. Keep the full gate intact.
- Reserve the full gate (`just check`) for task finalization, after implementation and review are complete. The
  maintainer runs it unless they delegate the run. A delegated run also waits for finalization. Leave the verification
  item in the Definition of Done unchecked until the final changes pass. Record the result in the task’s final summary.
- For changes limited to prose or planning metadata, skip Cargo. Format changed Markdown with
  `just fmt-md <changed .md files>`. Read edited Backlog records back through the CLI and validate changed OpenSpec
  specs with `openspec validate --all --strict`.
- For mixed changes, run the code checks and the applicable documentation checks.

Leave the Markdown files in `crates/ardent-format/tests/markdown/` unformatted: they are snapshot input, and `rumdl`
would change the outlines that the snapshots record.

The Rust files in `crates/ardent-format/tests/rust/` are snapshot input too. Do not name one `main.rs`, because Cargo
then builds it as a test target. Keep Rust input with a syntax error inline in a test, because a sync of this repository
reports every tracked file with a syntax error.

## Autonomy

You may, without asking: add or change code and tests inside a task's scope, add a well-maintained dependency that the
task needs (state why in the commit), and update `README.md`, specs, and docs to match new behavior.

Ask me first before you: decide a core design question (see above), change the `.ardent/` format after it is specified,
create Backlog tasks or milestones, or rewrite Git history.

<!-- BACKLOG.MD GUIDELINES START -->
<!-- backlog.md-instructions-version: 1.53.0 -->
<CRITICAL_INSTRUCTION>

## Backlog.md Workflow

This project uses Backlog.md for task and project management.

**At the beginning of each conversation in this project, run `backlog instructions overview` before answering or taking
action. Re-read it only if you have not read it yet in the current conversation.**

Use the overview to decide whether to search, read, create, or update Backlog tasks.

Before task lifecycle actions, read the matching detailed guide:
- `backlog instructions task-creation` before creating or splitting tasks
- `backlog instructions task-execution` before planning, changing status or assignee, adding a plan or implementation
  notes, or implementing task work
- `backlog instructions task-finalization` before checking acceptance criteria, writing final summaries, or moving tasks
  to terminal statuses

Use `backlog <command> --help` before running unfamiliar commands. Help shows options, fields, and examples.

Do not edit Backlog task, draft, document, decision, or milestone markdown files directly. Use the `backlog` CLI so
metadata, relationships, and history stay consistent.

</CRITICAL_INSTRUCTION>
<!-- BACKLOG.MD GUIDELINES END -->
