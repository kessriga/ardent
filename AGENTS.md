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

## Verification gate

Choose checks from the full task diff, including uncommitted changes. This rule also applies to older Backlog tasks
whose checklists list Cargo commands unconditionally.

- During implementation and review, run only `just check-fast` after a code change or a change to build, runtime, or
  test inputs. This includes the last fix in a review round. Inputs include manifests, lockfiles, plugin packages,
  fixtures, and examples that tests read.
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
