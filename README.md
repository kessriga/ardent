# Ardent

Ardent is a terminal outliner for structured text. It reads the files in a project, such as Markdown, Rust, or YAML, and
shows each file as a tree of nodes, in the same outline form that Roam Research and Tana use.

> **Status:** Ardent can initialize projects, manage plugins, sync source files and browse their outlines. Markdown,
> Rust and YAML supply outlines. Readers can create children, edit source properties and delete permitted subtrees in
> Markdown and Rust. They can also preview and approve an agent's plan to make those edits. The markdown-task view
> plugin shows stored deadlines on checkbox items. Run `backlog milestone list` for milestone progress.

## Idea

Most outliners own their content: you write inside the tool, and the tool stores the tree. Ardent works the other way
round. The source files stay the source of truth, and Ardent derives an outline from their existing structure:

- A Markdown file becomes a tree of headings, lists, and paragraphs.
- A Rust file becomes a tree of modules, items, and function bodies.
- A YAML file becomes a tree of mapping entries and sequence items.
- An HTML file becomes a tree of elements.

On top of that outline, Ardent keeps **views**: extra data attached to nodes. Examples are the cyclomatic complexity of
each function, or review comments from a team about a particular function. A view never changes the source file.

A structured, hierarchical picture of a project helps people. It should also help AI agents, which work better when they
can address a function or a section by its place in a tree rather than by line numbers.

## Install Ardent

On macOS or Linux, install a current stable Rust toolchain with Cargo, a C compiler and linker, curl and tar. From any
directory, run:

```sh
curl -fsSL https://raw.githubusercontent.com/kessriga/ardent/main/scripts/install.sh | sh
```

The installer builds Ardent from source. Add Cargo's install `bin` directory to your `PATH` (usually `~/.cargo/bin`). It
installs the datetime, markdown, markdown-task, rust and yaml packages under
`${XDG_CONFIG_HOME:-$HOME/.config}/ardent/plugins/` and keeps release copies beside the executable. Reinstalling
refreshes the user packages even when a component changes at the same version. Other named plugins and project copies
keep their files.

Installers that share a Cargo destination take turns publishing the release. Installers that target the same user
refresh the bundled plugins together, even when the executables are in different Cargo roots. The executable inherits
read and execute access from `bin`. Bundled packages inherit read access from `bin/plugins`, even when the installer
uses a restrictive umask. To set up a new group-writable Cargo root, pass the path to `just install /path/to/root` or
set `CARGO_INSTALL_ROOT`. If you use only Cargo's `install.root` setting, create the shared `bin` directory with the
intended permissions first. Keep `bin/.ardent-release.lock` in place.

If a command reports an interrupted installation, check that no installer is running. Move
`bin/plugins/.ardent-installing` aside and rerun the installer. Keep the saved directory and any sibling
`.ardent-retired.*` package backups until installation succeeds. The saved directory can contain the previous
executable. If the installer reports a directory for manual cleanup, the new release is ready and the owner of the old
files can remove them.

## Choose the plugins for a project

Run `ardent init` in the project root. Under **Enabled plugins**, use the arrows to move, Space to toggle a plugin, and
Enter to save. Press q, Escape or Ctrl-C to cancel. The first time, every box starts unchecked. Choose the plugins you
want this project to use. For example, select `yaml` to outline `.yaml` and `.yml` files. Then run `ardent` to browse.

Select `markdown-task` to edit checkbox deadlines. The picker checks `markdown` and `datetime` and shows which plugin
requires them. Space on a required row toggles whether to keep it enabled after you clear the last plugin that needs it.
Init saves only your explicit choices. Selecting just `markdown-task` produces the following entries in
`.ardent/config.yaml`.

```yaml
formats: {}
views: {markdown-task: {}}
```

Init uses installed packages. If it reports `markdown-task -> datetime`, cancel and run `ardent plugin install datetime`
to install a missing user copy. A broken project copy takes precedence over a user copy. Repair or remove the project
copy first. Sync and the browser follow the same dependencies, including in projects created before the upgrade.

Run `ardent init` again at the project root to change the selection. Each name appears once, even when you have both a
user copy and a project copy. The project copy takes precedence. If the effective copy is absent, has an invalid
manifest, or has the wrong kind for an enabled plugin, the picker marks the row missing and preserves its settings. An
uninstalled plugin the project never enabled does not appear in the list. Clearing a checkbox disables the plugin in
this project and leaves its files in place. If a YAML merge enabled the plugin, init keeps the other selected plugins
and their settings in the project configuration.

Init requires an interactive terminal. In CI, check in the project configuration and run package commands and
`ardent sync` without prompts. Init refuses to create a nested project.

### Manage installed plugins

Run `ardent plugin` and choose the user account or the project before making a selection. Packages already installed in
that scope start checked. Checking a release package installs or refreshes it. Clearing an installed package marks it
**Remove**. Confirming removes that copy, which can affect other projects when you choose user scope. Press q to cancel
before any files change.

For scripts, the named commands default to user scope. Add `--project` to install or remove a copy in the current
project. To list all installed copies with their versions and scopes, run `ardent plugin ls`.

```sh
ardent plugin install markdown
ardent plugin install rust --project
ardent plugin ls
ardent plugin remove rust --project
```

The browser names project-installed plugins that differ from the running release. The notice clears after you update
them. Run `ardent update` from anywhere in a project to replace installed release plugins with the copies bundled with
the running executable. This includes disabled plugins. The command replaces the whole package, including local edits
and extra files in a fork installed under the same name. A separately named fork keeps its files. Ardent keeps project
settings and supplies any missing bundled dependencies before upgrading a project copy of `markdown-task`. It reuses
installed user packages when the project has no copy.

In a shared project, Ardent preserves access rules for existing package files and directories. On Unix, an update that
cannot retain an existing owner leaves that plugin in place. Run the update with an account that can preserve ownership
throughout the package.

If one package fails, Ardent names it and reports which other packages it updated. On filesystems that require two
renames, Ardent temporarily saves the previous package in `.ardent/plugins/.ardent-update-<name>/`. After an
interruption, run `ardent sync` or `ardent update` to recover. Recovery also works after you clear the cache. If the
installed directory contains files Ardent cannot identify as the staged replacement, it leaves both copies in place and
prints the backup path. Move the installed directory aside, then run `ardent sync` to restore the backup. Other formats
remain available while you resolve the conflict.

A project package in `.ardent/plugins/markdown/` pins the project to that copy. Commit the package to share the pin.
After removing it, the next sync uses the user copy if one exists. A broken pin produces an error even if a user copy is
available. Sync retains the last good structures for that format and scans files for healthy formats.

### Share format plugins and settings

Each project enables its own plugins in `.ardent/config.yaml`. For example, selecting Markdown in init adds:

```yaml
schema: 1
formats:
  markdown: {}
```

Put shared settings in the optional `$XDG_CONFIG_HOME/ardent/config.yaml`. For example:

```yaml
schema: 1
formats:
  markdown:
    files: ["*.md", "*.markdown"]
exclude: ["vendor/"]
compilation_cache: project
```

The project chooses which formats run. For each enabled format, project settings override the corresponding user keys. A
project list replaces the whole user list. Prefixes merge by prefix name. To inherit user excludes, omit `exclude` from
the project file. The `exclude: []` written by init explicitly clears the list.

### Rename a Rust symbol and its references

With the Rust format enabled in your project and `rust-analyzer` on your `PATH`, semantic rename works without a User
Settings entry. The interactive project browser starts the server in the background when it loads the Rust plugin, so
indexing can run while you navigate. If Ardent opens a project inside a larger Cargo workspace, the first rename
refreshes the index to include changes in sibling crates. Closing the browser stops its server. If you disable the
server in User Settings, Ardent stops it even while sync waits for the project lock.

To turn it off, set `enabled: false` in **User Settings** (`$XDG_CONFIG_HOME/ardent/config.yaml`):

```yaml
schema: 1
language-servers:
  rust: {enabled: false}
```

To use another compatible server, set `language-servers.rust.executable` to its absolute path in User Settings. Omit
`enabled` or set it to `true` to use that server. Removing the whole `rust` entry restores the `rust-analyzer` default.

Press `C` in the explorer or outline, expand `rust`, select `>rust.rename` and press `p` to inspect its base,
`>lsp.rename`. Expand `arguments` to inspect the required `new-name` string. The Commands outline works offline. Esc
closes the inspector, and Esc in Commands returns to your previous selection.

The `>` prefix identifies a command. A command can ask for input and coordinate several actions. An action such as
`@rust.rename` makes one approved edit. Browsing the catalog never runs a command.

Select a named declaration and press `r`. The new-name prompt opens immediately. Enter submits the name for review. If
the language server is still indexing, the preview waits for it. Esc dismisses the prompt. Rename applies to named
functions, modules, types, traits, fields, variants, constants, statics, macros, and named generic and function
parameters.

To create a function, select a Rust impl that allows `rust.fn` and press `o`. Choose `rust.fn` if Ardent offers several
child types. Enter `reset` for the name and complete the remaining required properties. Review and confirm to insert the
function in the source and select its new node. A parent without the grant cannot create that child.

To try rename in the examples project, open `rust/gauge.rs`, select `fn observe` under `impl Observe for Gauge`, press
`r` and enter `observe2`. Expand the step to see three folded files. In `rust/gauge.rs`, the rename updates the trait,
its implementation and two test callers. In `rust/station_report.rs` and `rust/tide_alert.rs`, it updates the calls that
produce the bulletin and check the high-water mark. Expand a file and then a target to inspect an edit. The bundled
examples are Cargo targets. In your own project, include the source file in a Cargo target or a crate in
`rust-project.json` so `rust-analyzer` can resolve its symbols.

You can also select `mod gauge` in `rust/gauge.rs` and ask the agent to “rename mod gauge to gauge1”. The agent can
propose `rust.rename` with `gauge1` as its argument. Review the declaration and its references before approving the
plan.

For an external module such as `mod gauge;`, the preview also shows any file or directory moves proposed by the server.
Approval covers the listed moves and text replacements together. An occupied destination or excluded file prevents
approval. After an interruption, `ardent sync` uses the recorded approval to finish the remaining operations. Editing
the name property still changes only the declaration. Press `A` to inspect other refactorings for the current range.

When you start on a trait implementation, the preview includes the trait method, its implementations and their resolved
callers. When you rename a function parameter, Ardent checks that its uses still refer to that parameter after the edit.
If it cannot verify a use inside a local macro, it reports the location before approval. Ardent checks the references
again before the first write. If a caller is in an excluded file or outside the project, Ardent reports its path and
leaves the files untouched.

The `rust_lsp_rename_across_files` browser test exercises this flow with an installed `rust-analyzer`. Run
`cargo test -p ardent-cli --test browse rust_lsp_rename_across_files -- --nocapture` to see whether it ran or skipped
for a missing executable. The protocol tests use a local test server and work without `rust-analyzer`.

### Compilation caches

Compilation uses a shared per-user cache by default. Set `compilation_cache: project` in either config for a separate
cache per project, or `compilation_cache: user` to share it. Both live under `$XDG_CACHE_HOME/ardent/compiled/` (default
`~/.cache/ardent/compiled/`). Clear `shared/` to discard the shared compiled code or `projects/<project-id>/` to discard
one project's compiled code. The project ID is the BLAKE3 digest of its canonical root path. If the cache is unavailable
or inside the current project, Ardent compiles in memory. Ardent recompiles on demand. Installed packages, settings and
structure files live outside these caches.

While a project is open, previews, source actions, and sync reuse each format plugin’s in-memory instance and its
prepared outline query. Ardent rechecks the installed package before each action. Changing the manifest or component
loads a new instance. Quitting releases these instances.

### Sync a project

For each tracked file, Ardent keeps:

- the **structure** of the file, as human-readable YAML;
- zero or more **views** of the file, also as YAML.

`.ardent/` has two parts:

- **User data**, in git: `config.yaml`, project plugins in `plugins/`, and stored views in `views/`, such as the
  comments that people and agents write. The comments on `src/engine.rs` are in
  `.ardent/views/src/engine.rs/comments.yaml`.
- **Derived data**, in `cache/`, which git ignores: the structure files, the views that plugins compute, and the
  backlink index. When the cache is missing, Ardent rebuilds it from the source files and `views/`.

Run `ardent sync` anywhere in the project. It scans each tracked file that changed since the last sync and writes its
structure to `.ardent/cache/files/<source path>/structure.yaml`. It skips a file whose size, modification time, and
format plugin are unchanged, and it deletes the structure of a file that Ardent no longer tracks. Ardent follows git's
ignore rules, and it skips a subdirectory that holds its own `.ardent/` as a separate project. When a file has a syntax
error, `ardent sync` reports the file with the line and column of the error, keeps the structure from its last scan, and
exits with status 1.

Sync keeps requirement and invariant warnings in `.ardent/cache/verified/views/project.yaml`. After an edit, it rechecks
the files whose inputs changed and repeats warnings for unchanged files. A change to shared declarations or plugins can
require a full check. View plugins that read other files also require a full check when the project changes.

To recompute the warnings, delete that record and run `ardent sync`. On a project that has already finished syncing,
this leaves source files, configuration and stored views intact. Actions always check their current inputs before
writing.

### Browse one file

Run `ardent browse notes.rs` to open a single file, including an ignored file inside a project. Ardent matches the file
name against user-installed format plugins. It reports the matching names if several plugins claim the file. Project
pins and tracking rules apply when browsing the project.

Select a node to preview its source. Press `p` to inspect its properties and available source actions, or `e` to use its
effective edit action. When another view opens a file, Esc closes the file and returns to that view. Shortcut hints keep
their setting when you return. Saving writes to the opened file and checks that the file still matches the revision you
inspected. Single-file browsing creates no project or stored annotations.

If another editor saves the file during publication, Ardent reports a conflict. If a further save prevents a clean
restore, the message gives the directory containing the displaced version. Compare it with the current file before
retrying your edit. If Ardent stops during replacement, look for a `.ardent-*` staging directory beside the source file.
On Unix, single-file edits require a filesystem that supports atomic exchange of two file names. On Windows, Ardent
checks that the file’s named streams total at most 64 MiB before saving.

### Browse a project

Run `ardent` in an interactive terminal anywhere inside the project to open the browser. You can also run
`ardent browse`. Run `ardent --help` to list the commands. The browser shows the explorer while it syncs. The bottom
message bar names each format as Ardent verifies it. During preparation it shows the current format and how many of the
project’s formats are ready. If you open a file while its format loads, the browser opens it when ready. You can move to
another file or quit while Ardent waits for a plugin update to finish. If you open another file first, the earlier
result cannot replace it. The browser checks that the outline matches the source bytes before it displays either one.

The explorer on the left groups tracked files by directory. Directories start collapsed. Press Space to open one, then
Enter on a file to open its outline. The open file is cyan. When the Explorer cursor moves away, its new row is yellow.
Source shows the selected node’s text below the outline. Each pane has a label, and the active border shows where your
keys go. Repeated sibling labels display as `item.1`, `item.2` or `Install.1`, `Install.2`. A lone node shows its
original label. Below 60 columns, Explorer and the right side take turns using the full width. The right side keeps its
split or minimized line when you visit Explorer.

In every foldable tree, `├─` means another sibling follows and `└─` marks the last or only child. Follow `│` down to
find the next sibling, even if it is below the screen. In this example, the selected file `source.rs` belongs to
`render/`, and `tree.rs` belongs to `src/`.

```text
  ▾ src/
  ├─▾ render/
  │ ├─description.rs
> │ └─source.rs
  └─tree.rs
```

In a narrow pane, the outermost guides disappear first. Folding a branch updates the connectors for the rows that remain
visible, including inline properties.

Press Tab to show the selected node’s inline properties before its children. Press Tab again to hide them. You can keep
several nodes’ properties open while you read. For example, a Markdown checkbox item shows `⚬ checked: true` or
`⚬ checked: false`. Each plugin chooses which properties to show. The Rust plugin shows written visibility and types
where they apply. Expand a function to see the parts that contain code. For example, the `observe` method under
`impl Observe for Gauge` in `examples/rust/gauge.rs` shows `params` and `body`. Its `review` tag adds an empty `review`
child and sets the reviewer to Ada. Select any part to preview its source.

The Source pane shows a selected node relative to its indentation. For example, selecting `Gauge` aligns the doc
comment, attribute, declaration and closing brace at the left edge, with the fields indented four spaces. Selecting a
nested Markdown list item keeps its continuation lines indented relative to the bullet. For a group enclosed in braces,
brackets or parentheses, a closing delimiter on its own line sets the base indentation. Select the file node to see the
original layout.

In `examples/rust/shift_log.rs`, expand `write_entries` and then `where` to select either constraint in source order.
The writer's `Write + ?Sized` bounds share a single predicate. The function’s inline properties show
`return-type: fmt::Result`.

Each node inherits the Boolean `show-when-empty` property from `system.root`. It defaults to true. The Rust plugin sets
it to false for the four function parts. For `fn ping() {}`, the browser hides all four. A body containing a comment is
visible. The four node paths remain available to links and computed properties. To show empty parameter lists throughout
a project, add this entry to `.ardent/config.yaml`:

```yaml
tag-extensions:
  rust.params:
    show-when-empty: true
```

Press `p` to inspect the node's immutable `base`. For example, a Markdown heading has base `markdown.heading` and an
integer `level`. A checkbox has base `markdown.checkbox` and a boolean `checked`. A Rust function has base `rust.fn` and
shows its written `visibility` and `return-type`. An explicit `-> ()` supplies the value `()`. An omitted return type
has no value. Fields and parameters use `declared-type`. In a CEL formula that previously used `node.properties.type`
for the written type, use `node.properties["declared-type"]`.

Press `p` in Outline or Source to see the selected node’s properties. The viewer lists every declared property,
including empty ones. Press Tab on the outline node to see the inline list. There, `show-when-empty: false` hides the
property until it has a value. An empty row does not create a value in the source. The title shows the node’s label
followed by `properties`. Select a row with `j` / `k` or Down / Up. A right arrow marks a folded row. Press `l` to
unfold it or `h` to fold it. On a leaf, `h` takes you to its parent. Press `?` to show or hide the primary keys from
your keymap, including the group controls. Esc goes back one level and `q` closes the list. Press `e` on a writable
value to edit it. Press `v` on `content` or a multiline value to open its read-only viewer. Text starts at the left edge
and nested lines keep their relative indentation. Scroll with `j` and `k` or Page Down and Page Up. Esc returns to the
same property. When hints are on, the footer shows the editing controls.

On a Rust function, read its written visibility in the `#rust.fn` group. Unfold `base: #rust.fn` to see the same
definition that `t` opens. Its values, declarations, children and action grants belong to `#rust.fn` wherever you unfold
that reference. On the function itself, unfold `children` to inspect its fixed children, including an empty `where`
clause. Ordinary outline children, such as individual fields of a struct, stay in the outline.

Unfold `tags` to see each additional tag, such as `#review`. Press `p` on an entry to inspect the reference. A plain
assignment has no reference fields. Press `t` or unfold `#review` to see its definition. To edit `reviewer: Ada` on this
function, select the value under the function's `#review` group. On a tag definition, press `p` on a tag application to
read its `required` flag. Tab on the outline node shows the properties marked `inline` in a flat list.

Press `t` on a base or an individual tag to open its definition, even when the row has no values to unfold. For
`rust.fn`, the window titled `#rust.fn properties` lists declared children, properties and action grants. Expand
`actions` and inspect `@set-property` to see the properties the tag permits setting. Press `A` on a function in the
outline to see which actions apply to that function. Esc takes you back to the row you selected.

From the list or a selected inline row, press `p` to inspect its declaration. For example, `⁘review.priority properties`
shows the value type `Integer`, the `inline` setting and the description. Press `p` on a node’s base row to open
`⁘system.root.base properties`, or `t` to see the tag’s properties, such as `#rust.fn properties`. On an ordinary
property, `t` opens `#system.property`. On an action or argument entry, it opens `@system.action` or `#system.argument`.
Esc returns to the row you selected. Press `p` on `children` to open the `system.tag.children` declaration. Unfold it,
select a child and press `p` to open its own properties. On a tag definition, the same key opens the child’s defaults. A
child supplied solely by a project tag has base `#system.node`. Select any other property directly and press `p` for its
declaration. Each property occupies one line. A value that continues beyond the available width ends with `...`. In the
viewer, use Page Down and Page Up to read a long scalar on that same row.

On `fn observe #review` in the gauge example, press `p` and select `description`, `issue.priority`, or
`review.priority`. Press `e` to fill an empty value and Enter to save it on this function. The two priorities accept
integers and are independent. Ardent stores these values in the node's `@tags.yaml` entry. If you give an untagged node
its first description, Ardent creates its entry on save.

In the gauge example, press Tab on `fn observe #review` to see `reviewer: Ada` inline. To hide it, select the reviewer
in the property viewer, press `p`, then edit `inline` to `false` with `e` and Enter. This updates `review.reviewer`
everywhere it is used. To hide the inline row only when it has no value, change `show-when-empty` to `false` on its
declaration. Editing `Ada` itself changes the reviewer on that function.

To explain a property, press `p` on its row, select `description` and press `e`. You can add a missing description or
clear an existing one. To describe or recolor a project tag, select the tag, press `t` and edit `description` or
`color`. A six-digit hex color such as `#5088cc` previews while you edit. Press Enter to save.

To show empty parameter lists on every Rust function in this project, open a function’s properties with `p` and press
`t` on `base: #rust.fn`. In `#rust.fn properties`, unfold `children`, select `params` and press `p`. The title reads
`#rust.fn → params properties`. The row shows `show-when-empty: false`, inherited from `rust.params`. Press `e` on that
row, replace `false` with `true` and save with Enter. An explicit setting on an individual parameter list takes
precedence. Clear the field to restore the inherited value. The same steps on `generic-params` control empty generic
parameter lists.

```yaml
tag-extensions:
  rust.fn:
    child-defaults:
      params:
        system.root.show-when-empty: true
```

The list shows editable properties from the child's base and its contributing tags. It also shows defaults already
configured for that child. For example, a saved `review.priority` default appears there and applies to children tagged
with `review`. Clearing its last configured value removes the row from the list for an ordinary Rust parameter list.
Node property windows have cyan borders. Tag definitions and their child defaults have light blue borders. Property
declarations have yellow borders. Actions have magenta borders. Open `@set-property` to see `name: set-property` and
`base: @system.action`.

To hide empty inline `visibility` rows for Rust items in this project, open `⁘rust.vis-item.visibility properties`,
select `show-when-empty`, press `e`, and enter `false`. A function with `pub(crate)` still shows its visibility. To show
empty rows inline again, open the function’s property viewer, select `visibility`, press `p` and set `show-when-empty`
to `true`. The project setting is stored in `.ardent/config.yaml`.

```yaml
tag-extensions:
  rust.vis-item:
    property-overrides:
      visibility:
        show-when-empty: false
```

To see a stored deadline, select `markdown-task` in `ardent init`. The example project already enables it. With the
packages installed, run `ardent` in `examples/`, open `notes.md` and select the second checkbox, “Send the report”.
Press Tab to see `checked: false`, `issue.priority`, `review.priority` and `deadline: 2026-12-01`. On the first
checkbox, Tab shows `checked: false` and an empty `deadline` row. Select `deadline`, press `e`, enter a date such as
`2026-12-04` and press Enter to save.

To change the second checkbox’s deadline, press Tab on the node. This opens its properties and places the cursor on the
first row. Press `j` until you reach `deadline`, then press `e`. Replace the value with a calendar date such as
`2026-12-04` and press Enter. If the date is invalid, the editor keeps your draft and the bottom message bar shows the
plugin’s reason. In the standard editor, press Esc while typing to discard the draft. Press Esc from the row to return
to the outline. You can also use these steps to correct an older deadline that contains free text. While a save waits
for another Ardent command, Ctrl-C still closes the browser. Shift+Tab switches panes and keeps your place in the draft.
If a refresh removes the node or its file while you type, the browser tells you why the draft closed.

The deadline has type `#datetime.DateTime` and base `#datetime.date-property`. Expand a saved deadline to see its
required `date` and optional `time`. Enter dates as `YYYY-MM-DD`. The editor checks the calendar date on Enter and
leaves time unset. If the provider is missing, stored text stays visible and read-only. Reinstall `datetime` to resume
editing.

To use dates on any node, enable `datetime` directly under `value_plugins: {datetime: {}}` and declare a property such
as `due: {type: datetime.DateTime}` on a project tag. Press `p` on the property to see `base: #datetime.date-property`
and `type: #datetime.DateTime`. Press `t` on the type to inspect its fields, functions and `property-base`. Ardent
derives the base whenever it resolves the property. Store only the type in the member declaration.

Select a populated date in the property list or inline properties and press `>`. Type `next` or `datetime.next` to find
**Next date**. Press Enter to run it. Press Esc to close the menu and keep the property selected.

On `⁘issue.due`, Next date changes `2028-02-28` to `2028-02-29` in the project tag view. Previous date restores
`2028-02-28`. On `⁘markdown.task.deadline`, Previous date changes `2029-01-01` to `2028-12-31` in the Markdown task
view. Both edits preserve the source file.

An empty, invalid or read-only date offers neither edit. A missing provider also disables both commands. If the property
changes while the command runs, reopen the property and try again. The pure formula
`nextDate(node.properties["issue.due"]).date` also works on a valid read-only date and leaves the property unchanged.

Press `T` to find types in the tag catalog. Both `#system.String` and `#datetime.DateTime` inherit from `#system.type`.
String uses the default property base, `#system.property`. The datetime plugin supplies the same specialized base for
project dates and Markdown deadlines. To hide empty inline dates by default, set `show-when-empty: false` on
`datetime.date-property` under `tag-extensions`. This works whether you enable `datetime` directly or through
`markdown-task`.

The `markdown-task` view plugin adds `#markdown.task` to the `tags` of `#markdown.checkbox`. Every checkbox inherits its
optional `deadline` through that tag. In `notes.md`, the first checkbox has no assigned tags and the second lists
`#urgent` and `#review`. Inspect `#markdown.checkbox` and unfold `tags` to find the mixin. In the property list, select
`deadline` and press `p` to inspect the `markdown.task.deadline` declaration. Editing the date saves it in
`fields.deadline` in `.ardent/views/notes.md/markdown-task.yaml`. Disabling the view plugin removes its tag and deadline
from the inspector. The Markdown source and stored entry keep their contents.

For any writable stored property, the first save fills the field in the plugin’s existing view entry for that node. If
the node has no entry from that plugin, Ardent creates one on save. Opening or canceling the editor creates nothing. If
two existing entries could take the new value, Ardent reports the ambiguity and leaves both intact.

The same checkbox in `examples/notes.md` appears as `item.2 #urgent #review`. Only additional tags appear after the
label. Both priorities appear inline because each tag declares `type: integer` and `inline: true`. The short form
`priority: integer` shows the value only in the property modal. Press `p` to see `issue.priority` under `#urgent`, the
first assigned tag that inherits it, and `review.priority` under `#review`. Press `e` to edit it. Editing the review
priority preserves the issue priority. The other checkbox has its own properties and no tag suffix.

The [example project config](examples/.ardent/config.yaml) declares the tags under `tag-definitions`. Each custom tag
defaults to base `system.tag` and can supply its own RGB color. Set `base: issue` on a new project tag to inherit the
properties of `#issue`. The base can name any existing tag, including a structural type such as `markdown.checkbox`.
Ardent checks the base and additional tags together for cycles. Both `urgent` and `review` declare `tags: [issue]`, so
each inherits the integer `issue.priority`. The `review` tag declares a second integer called `priority`. In the
property viewer, follow a tag’s `base` to see its prototype. A structural type such as `#rust.fn` has base
`#system.node`. A mixin such as `#rust.vis-item` has base `#system.tag`. The base of `#system.node` is `#system.tag`,
whose base is `#system.root`. Ardent follows both `base` and every entry in `tags` at each step. A property reached by
two paths appears once.

Inspect `actions` on a tag to see the actions it declares or inherits. The `#system.tag` prototype supplies
`@set-property`. The `#system.node` prototype also supplies `@create-node`, `@move-node` and `@delete-node`. To find
which children you can create on a particular node, inspect the `child-type` argument of `@create-node`. Its choices
come from explicit child-type grants in the format plugin or the project’s tags. A structural leaf still shows
`@create-node` in its properties. If it has no child-type grants, the selector is empty and creation cannot run.

The `content` property shows the text the format extracts. For a Markdown checkbox written as `- [x] Done`, that is
`Done`. For a Rust function body, it is the code between the braces. When the format supplies no value, Ardent uses the
Source passage. For example, a Rust parameter shows its declaration, a list shows its items, and a file shows the whole
file. The property viewer shows single-line content directly and multiline content as `content: (N lines)`. Press `v` on
either to open **View content**.

Select `source-range` to see where the node appears in the file. The offsets count bytes from zero and exclude the end.
Press `v` on that row to read the exact passage, including markers, braces and original indentation. This also works for
a single line. Unfold the row to see its integer fields, `start` and `end`. Its formula, `sourceRange(node)`, reads the
span from the outline. In CEL, `sourceRange(node).end - sourceRange(node).start` gives its length in bytes.
`sourceRange(node)` returns `null` for project-only nodes and unwritten syntax, such as a missing Rust `where` clause.
An empty file has the range `0..0`.

For a writable `Range` property such as `foo: 12..27`, unfold the value and press `e` on either field. The parent shows
the range and has no edit action. Press `p` on a field to inspect its type, owning property and edit action. Use `Tab`
to switch fields in the draft and `Enter` to save both endpoints. The start can equal the end. If the property declares
a fixed list of allowed ranges, editing either field opens that list. Select a whole range to keep its endpoints
together.

Inspect the shared `system.node.content` declaration with `p`. An existing `show-when-empty` override on a former
format-local `text` property still applies on that type. To set the shared default, set `property-overrides.content`
under the `system.node` entry in `tag-extensions`.

A tag can require named direct children. For example, `children: [review]` under the `review` definition gives every
node carrying that tag a `review` child. If no source child has that name, Ardent shows an empty child. Selecting it
leaves the source preview empty. A child required through more than one tag appears once.

When editing a Boolean, press `e` and choose `false` or `true` from the dropdown. Type parts of a name to filter and
rank the choices. For example, `sys ro` finds `#system.root` in a tag dropdown. Use Ctrl+j/Ctrl+k or Down/Up to move,
Enter to accept the selection and Esc to cancel. A nonempty `allowed-values` list offers its choices in declaration
order until you type a search. An empty list permits any otherwise valid value. You can save an empty String when the
choices permit it. A Reference still needs an eligible target.

A project property can refer to a tag. For example, `route: {type: tag, allowed-values: [urgent, review]}` lets you
choose either tag and stores its ID, such as `urgent`. Omit `allowed-values` or set it to `[]` to choose from the
project's known tags. For `List<Tag>`, this rule applies to each item. For example, `system.root.tags` shows
`allowed-values: []` and its editor offers the current tags.

A property can supply a starting value when an operation asks for a default. For example,
`priority: {type: integer, default: 5}` supplies 5 for that property alone. Ardent checks an explicit default when you
save the declaration. Without one, Ardent checks the type's default when the operation requests it. For example, an
Integer can have a minimum of 1 even though its intrinsic zero falls outside that range.

Boolean defaults to `false`, Integer and Number to zero, String to `""`, List to `[]` and Range to `0..0`. Other
built-in types and `datetime.DateTime` supply no value. A plugin can supply its own fixed default. Assigning a tag
leaves missing properties unset. A default never replaces an existing value.

A newly declared constrained String starts unset. Its value stays blank until you press `e` and pick a choice. If you
choose the empty String, the row shows `(empty)`.

A tag lists the properties it requires by qualified name. Open its definition, select `requires`, and press `e`. Enter
qualified names separated by commas, such as `issue.priority, review.state`. Each property must be available through
that tag. The read-only effective list names every contributor. The fixed formula `union(this)` keeps inherited
requirements. A `*` marks required properties in the property list and inline.

The following configuration adds `review` to each Rust field. Enter a name and a Rust type to create a field. Ardent
leaves `review.priority` unset and lists the field under `E`. Open the priority in the Inspector to accept the suggested
value of 5 or enter another integer.

```yaml
tag-definitions:
  review:
    properties:
      priority: {type: integer, default: 5}
    requires: [review.priority]
tag-extensions:
  rust.field:
    tags: [review]
```

To migrate `priority: {type: integer, default: 5, required: true}`, remove `required: true` and add
`requires: [review.priority]` on `review` as shown above. Ardent reads the old spelling and converts it when you save
the declaration. Node-local requirements stay on their view entry with keys such as `self.priority`. Back up the
configuration and authored views together before using an older version of Ardent.

Adding a requirement changes the declaration alone. For example, if 100 nodes lack a priority, Ardent leaves their view
entries alone. An inherited value continues to follow its provider. Each node with a missing priority appears in the
error outline. Press `E` and unfold a node to find the property.

A required property needs a valid result. Its formula can guard an optional input. For example,
`has(node.properties.start) ? node.properties.start + 1 : 7` returns 7 when the node has no start value. If a
calculation fails, the property stays required and its value is invalid. Ardent preserves the formula, node and local
input so you can repair them.

When you create a node, Ardent asks for the inputs its format needs. For example, a Markdown heading needs a title. You
can create the heading, create a tag or assign it without entering `review.priority`. A formula such as
`this.value == null ? 7 : this.value` can satisfy the requirement. If it fails, you can edit the property afterward.

When creating a node, you can supply a Reference only to an existing node. A formula can refer to the new node itself,
even when you create the first heading in a project. Each Reference the formula returns must match the property's target
tag, if specified. This applies to every item in a list of references.

If you set a divisor to zero, Ardent saves the value. The Inspector shows which calculations failed and why. A change to
a parent, inherited value or reference target can affect other nodes and files. Run `ardent sync` to see their
diagnostics. A formula on a tag can leave a node input for the instances that supply it.

Ardent checks explicit values against their declared types, choices and reference restrictions. Tightening a bound can
exclude a calculated result. The new bound takes effect and the calculation shows an error.

In a node-local formula, `node.properties.start` reads the node's own `start` when a tag declares the same name. You can
also write `node.properties["self.start"]`. Use `node.properties["task.start"]` to read the tag's property.

A missing result, empty String or empty List leaves a requirement unsatisfied. Zero and false satisfy it. An explicit
clear in `owned-empty` survives sync. Press `r` to remove the override and follow the provider again. After a repair,
the next refresh removes the error. Sync still reports malformed storage and invalid declarations.

When editing a view file by hand, quote strings such as `"yes"`, `"no"` and `"ON"`. The YAML reader treats those words
as booleans without quotes. Ardent adds the quotes when it saves a string.

#### Invariants and action preconditions

An invariant reports a problem on the saved entity. A precondition checks whether an action may start. For example, the
following tag allows two completions out of three. Reducing the frequency to two while the task is active would break
the invariant. An action can raise the count to three and set `active` to false together.

```yaml
tag-definitions:
  task:
    properties: {count: integer, frequency: integer, active: boolean}
    fields: {task.count: 2, task.frequency: 3, task.active: true}
    invariants:
      - name: valid-progress
        formula: >-
          !has(entity.properties.frequency) || !entity.properties.active ||
          entity.properties.count < entity.properties.frequency
        message: Frequency must exceed the completed count while this task is active.
    preconditions:
      set-property:
        - name: lock-count
          formula: arguments.property != property(task.count) || arguments.value >= 0
          message: Enter a nonnegative count.
```

You can also put these lists under `tag-extensions`. Each rule has a local name, an optional description, a pure Boolean
Common Expression Language (CEL) formula and a message. In a rule, `entity` is the tag or node that Ardent checks. Use
`type(entity) == ardent.Tag` to select a tag-specific branch. On a node, `entity` and `node` refer to the same
`ardent.Node`. Read effective values through `entity.properties`. Use a qualified key such as
`entity.properties["task.count"]` to distinguish properties with the same name. On nodes, `node`, `children` and
`descendants` refer to the current outline. Guard optional values with `has`. Only Boolean true passes. A failed
precondition blocks its action. A failed invariant appears in the error outline.

A precondition may also read typed `arguments`, the local date `today` (`YYYY-MM-DD`) and `now` (an RFC 3339 timestamp
with its offset). Both times come from one clock reading. For example, a project with an existing `task.markDone` action
and an ISO date string `start` can require `today >= entity.properties.start` on `task.markDone`. The Inspector shows
why an action is unavailable. Ardent defers a check when it reaches an unanswered argument. For example,
`node.name != "Locked" && arguments.value != ""` immediately blocks an edit on a node named `Locked`. On other nodes it
waits for the proposed value. Ardent checks the rule again on execution. A rule grants no permission by itself. When one
action changes several files, Ardent checks the time before the first write. If the time window closes during the write,
Ardent can still finish the action or resume it during sync.

For `move-node`, use `arguments.direction` with `arguments.sibling` for `before` and `after`, or with
`arguments.destination` for `into`. Ardent checks each placement separately. The proposed outline includes stored
properties and required children that move with the node. For `create-node`, Ardent checks `arguments["child-type"]`
before asking for initial values. For `set-property`, `arguments.value` has the property's declared type, including
node-local properties. A range exposes `start` and `end`. When you assign tags, `arguments.value` contains the proposed
list of tags. For example, a rule can prevent assignment of `#special` with
`arguments.property != property(system.root.tags) || !(tag('special') in arguments.value)`. The receiver still shows the
current tags.

Expand `invariants` on a tag or `preconditions` on an action to read the effective rules. Follow `owner` to the
declaring tag. Ardent checks each inherited rule once, even when several tags grant the action. In the Inspector, select
`local rules` on the tag and press `a`. Edit the JSON object in one draft. For an invariant, enter
`{"name":"valid","formula":"entity.properties.count >= 0","message":"Check count"}`. Add `"action":"set-property"` for a
precondition. Press Enter to save or Esc to cancel. Expand the list and use `e` to edit an item or `d` to remove it.
Only project contributions on that tag are editable. A precondition can be false when you save it. You can also save a
failing invariant and repair it later.

Use `property(task.count)` to compare declarations. The argument and the lookup both produce an `ardent.Property`. The
guard above rejects a negative value for `task.count` and leaves `review.count` alone. Comparing the declaration
directly with the string `'task.count'` returns false. Use `arguments.property.qualified_name` when you need text. Use
quotes for names outside CEL identifier syntax, as in `property('utils.checkbox.is-checked')`. On a node,
`property(self.priority)` identifies that node's local declaration. Use `property('self.review-note')` for a name with a
hyphen. Ardent resolves the local name only when CEL runs the lookup. `property()` rejects names that include a private
view entry ID. Use `tag('task')` and `action('set-property')` for tags and actions. Each declaration exposes `name`,
`qualified_name` and a `properties` map of metadata.

In a rule on a parent, `property(self.priority)` looks up the parent's declaration. Use `c.properties['self.priority']`
inside `children.all(c, ...)` to read each child's own value. A missing key and a failed calculation have different
effects. You can guard a missing key with `'self.priority' in c.properties`. Reading a failed calculation fails the
rule.

Equality and list membership compare declarations by type and qualified name. For example, on the tag `#review`,
`entity == tag("review")` is true. This comparison loads no property values. The same holds when you pass the tag
through a map, filter a list by name or mix tags and actions in a list. Use `entity.properties` to read the tag's
effective values and `tag("review").properties` to read its metadata.

Inside a loop, a variable named `task` takes precedence over the tag name. Use `property(.task.count)` to select the
tag's declaration there. The leading dot also works with `property(.self.priority)` and types such as `.ardent.Node`.

Renaming a property leaves formulas and rules unchanged. Ardent validates the proposed project. Check any formulas that
use the old name. For example, after renaming `task.count` to `task.total`, a rule that calls `property("task.count")`
can fail the next time it reaches that call. A short name can also resolve to another property.

When an invariant fails, `ardent sync` reports its owner, name, target and message. You can repair one node while
another still fails. Ardent keeps a broken project rule editable. A broken precondition prevents its action from
starting. A false precondition simply makes the action unavailable.

Back up the configuration and plugin packages together before opening the project with an older reader that does not
recognize these fields.

Project tags accept new properties and children by default. To extend an existing tag, add a `tag-extensions` entry.
This example gives each node carrying `review` an `approval` child and declares a string property named
`review.decision`.

```yaml
tag-extensions:
  review:
    children: [approval]
    properties:
      decision: string
```

Set `final: true` on a definition to close it to new property and child declarations. Rust's `rust.fn` and `rust.field`
are final. A project can still set their declared properties, including `tags`, or assign `review` to one function and
store `review.decision` in its tag entry. The child and value belong to the outline and leave the Rust file untouched.
For projects using the earlier extension flags, either flag set to false makes the definition final.

To declare a property on one node, select it in the outline and press `p`, then `o`. The name starts empty, in Insert
mode with the Vim editor. Type parts of the property name, including its owner if needed. Use Ctrl+j/Ctrl+k or the arrow
keys to highlight a suggestion, then press Enter. The choices include built-in properties, format and view plugin
declarations, project properties, computed properties and declarations on other nodes. A project property such as
`#team.severity` creates a local property named `severity`. Selecting `⁘system.tag.color` creates a local Color property
named `color`. Each copy keeps the declaration's type and settings. Later edits to the original leave the copy intact.
Press `d` on a copy in its owner's property viewer to delete it after confirmation.

To declare a new property, type its name and accept the first Create choice. For example, on the function `parse`, enter
`review-note` for `system.root.name`, choose `String` for `system.property.type`, then confirm `Unrestricted`. The empty
property appears at the bottom of the function's group. Press `p` on the row to inspect `parse.review-note`, or press
`e` to give it a value. Other functions keep their own declarations. To add a property to a tag shared by several nodes,
first inspect the tag with `t`, then press `o`. The current viewer determines which entity receives the declaration.

Press `p` on a property to see its local `value` and its `formula`. The property row shows the result of the formula.
The default formula, `replace(this)`, takes the last value supplied by the base and assigned tags unless the receiver
has its own value or explicit clear. A local list replaces the entire inherited list.

A property with no formula shows only its local value. For example, `system.tag.final` and `system.root.description`
have no formula. A fresh `parse` starts with `final: false`, even though `rust.fn` is final. Declared writable
properties on a final entity still accept edits, including new items in a list. A default for a particular named child
still applies to that child.

A project tag can supply a value under `fields`, keyed by the qualified property name. Here `urgent` inherits the
declarations from `review` and supplies its own priority:

```yaml
tag-definitions:
  review:
    color: "#999999"
    properties:
      priority: integer
      note: {type: string, formula: null}
      labels: {type: list<string>, formula: "union(this)"}
    fields: {review.priority: 1, review.note: "Check with the reviewer", review.labels: [a, b]}
  urgent:
    color: "#aa0000"
    tags: [review]
    fields: {review.priority: 3, review.labels: [b, c]}
```

A node tagged `urgent` shows priority 3 and an empty note until it supplies its own values. Inspect `review` itself to
read its note. In a project tag's viewer, press `e` on a project property to set its value for that tag. Press `r` to
remove the override.

On `urgent`, `review.labels` displays `[a, b, c]`. Its local `value` is `[b, c]`. The list formula `union(this)` visits
each ancestor once and keeps the first occurrence of each item. Removing the local `b` leaves the inherited `b` visible.
Use `a` to append a local item or `d` to remove a local item. Appending an inherited item saves a local copy, so it
remains visible if the ancestor drops it. You cannot delete an ancestor's item here.

A Common Expression Language (CEL) formula can read the property's local input with `this.value`. On a tag or a node,
use `replace(this)` to include a provider when the receiver has no input. For an integer list,
`union(this).filter(n, n > 0)` keeps only positive items.

Only a node supplies `node`, `children` and `descendants`. If an inline formula reads `node.properties`, inspecting the
tag itself shows an error. To try the calculation on one node, add these properties and the local priority to that
node's `@tags.yaml` entry. Keep any existing properties and fields.

```yaml
properties:
  priority: {type: integer, formula: "this.value * 2"}
  next: {type: integer, formula: "node.properties.priority + 1"}
fields:
  self.priority: 4
```

The node displays 8 for `priority` and 9 for `next`. The inline formula for `next` reads the displayed priority as an
integer. Reading `node.properties.priority` inside the formula for `priority` creates a cycle. Ardent reports the error
and keeps the local 4.

Ardent checks declarations even on unused tags. A single sync reports errors in property formulas, invariants and
preconditions together. For example, `ardent sync` reports a String result for the Integer formula `node.name` and exits
with status 1. Some errors depend on the input. A test on every child can succeed on an empty list and fail after the
first child appears. Ardent reports that failure when the test runs.

You can save and reopen a broken property formula. The Inspector shows the cause and any source location before the
formula excerpt. If the formula reads a failed property, the Inspector shows the original error first. The names below
it trace the path to the failed property.

The message bar shows the document's error count in red at the right edge, for example `E: 14`. The label follows your
shortcut. When you create a node, choose a command or edit a value, the bar shows `Errors: 14` because the shortcut is
unavailable. You also see this label if you unbind the shortcut. The count disappears when you fix the last error. A
narrow bar can show just the number. An invalid stored value counts once, even for an optional property. The editor
keeps its original text so you can correct it.

Press `E` in the explorer, outline or source pane to see nodes with errors. The **Project declarations** section lists
problems on tags, including unused tags. Press Enter or `p` on the section to read all its messages, or unfold it and
open one error. The text wraps to fit the window. Esc returns to the selected row.

Unfold a node with Right, `l` or Space to see its invalid properties and failed invariants. Select a property and press
Enter or `p` to open it in the Inspector, where you can read the cause above the declaration. If you assign Enter to
another action, use the inspection shortcut shown in the hints. From either the outline or the source pane, press `E`,
Esc or `q` to return to the document. The outline and sync messages use names such as `self.priority` for properties
declared on the node.

To fix the Integer formula, edit `local formula`, enter `node.name.size()` and press Enter. The count updates on
refresh. You can fix one error while others remain. Independent results stay available. Run `ardent sync` again after
the last repair.

A precondition that reads a failed property blocks its action. Even `has(node.properties.deadline) || true` fails when
the plugin cannot read the stored deadline as a date. In `true || has(node.properties.deadline)`, CEL skips the read.
`"deadline" in node.properties` checks only the key. You can still read the original text through `node.views`. Counting
the keys, iterating over them or comparing the map with another map requires every calculation and stored value in the
map to be valid. Counting nodes with `size(children)` or `size(descendants)` reads no node fields.

Sync reports an unreadable view file even when a formula skips it. For example,
`true ? 7 : size(node.views["markdown-task"])` still returns 7. Reading the broken view or counting all the views
reports the error in the formula too.

Omit `formula` to inherit the property prototype's expression. Write `formula: null` to clear it. The quoted
`formula: "null"` evaluates successfully and leaves the property unset even when it has a default. Empty text, an empty
list, zero and false remain values. Use `x` to clear a formula. The editor rejects a blank expression. Restoring
inheritance can leave a required value missing. The Inspector shows the error until you repair it.

Ardent reads older `inherit-value: false` declarations as `formula: null` and treats true as omission. If the declaring
tag already supplies a `computed` expression, Ardent keeps that expression. Use only one setting per declaration.
Opening a project preserves its existing declarations and detached values.

Project tags can grant source actions with
`actions: [[create-node, rust.fn], [set-property, rust.vis-item.visibility]]`. For `set-property`, use the property’s
declaring type and name. A node inherits grants from its base and assigned tags. The active format plugin determines
which granted actions it supports on that node.

To grant a plugin workspace action, declare its qualified ID on an owner, for example
`actions: [[workspace, rust.rename]]`. A node can use it when the node inherits the declaration and a registered
provider supports it. To disable it on one node, use its action toggle or store `disabled-actions: [rust.rename]` on the
node’s tag entry.

The [per-source tag entry](examples/.ardent/views/notes.md/@tags.yaml) holds the assignment and values under `fields`:

```yaml
tags: [urgent, review]
issue.priority: 3
review.priority: 1
```

A concrete node stores its own declarations under `properties` on that same anchored entry. It can declare `priority`
even if its tag already declares that name. Ardent reserves `self` for the current node, so you cannot use it as a tag
ID. The two values have different keys.

```yaml
properties:
  review-note: string
  priority: integer
fields:
  tags: [review]
  review.priority: 1
  self.priority: 3
```

Here `review-note` survives reopening with no value. The declarations and values follow the entry when sync reattaches
it after a rename or move. If the node disappears, its orphaned entry retains both for recovery.

Use `allowed-values` for fixed choices on either owner. A declaration such as
`reviewer: {type: {reference: {target-tag: review}}}` offers references to nodes with the effective tag `review`,
including nodes that inherit it through another tag. In a property value or picker, a reference such as
`@[list.md#list.1/item.1]` appears as `item.1` in pink. An orphaned reference appears as `×item.1`. Move the cursor onto
the row or picker choice to see the full stored address.

To change a declaration, select the property and press `p`, then select a setting and press `e`. On properties declared
by the project, including a node's own properties, you can edit `name`, `formula`, `inline`, `show-when-empty` and
`description`. Renaming a declaration keeps its saved values. Unfold `allowed-values` with `l` or Right to see each
choice. Press `a` on the list or anywhere inside it to append, `e` on an item to change it, or `d` on an item to remove
it. Enter saves the item. In the standard editor, Esc cancels. In Vim Insert mode, Esc returns to Normal mode and keeps
the text you typed. When declaring a property, its name and each new blank choice start in Insert mode. Renaming a
choice updates its uses. If a removed choice is still in use, the editor shows the count and asks you to choose its
replacement. Removing the last choice allows any value of the declared type. Number choices treat `1` and `1.0` as the
same value. If an older declaration contains both, you can remove one occurrence and keep the saved uses. For a
Reference or List of Reference, unfold `type` and edit `target-tag`. Enter a tag ID to restrict each reference or clear
it to allow any target. If a new restriction would exclude a saved value, Ardent reports the conflict and preserves the
declaration. When you save fixed Reference choices, each target must exist and satisfy the target-tag setting, including
choices you kept. If a target file fails to scan, fix it and retry the restriction change.

To set an Integer range, press `p` on the property, unfold `type` with `l`, and press `e` on `min` or `max`. Both
endpoints are optional and inclusive. On a List of Integer, the same range applies to every item. Press `x` on a bound
to clear it. For example, with min 1 and max 5, you can save 1 or 5. Clearing min also permits 0. If fixed choices are
present, each choice must fit within the range. Ardent rejects a tighter bound that would exclude a saved value or
choice.

In project and view YAML, write `type: {integer: {min: 1, max: 5}}` for a scalar or
`type: {list: {integer: {min: 1, max: 5}}}` for list items.

Press `d` on a property the node or tag declares to open a confirmation dialog. Enter deletes the declaration and its
saved values. Esc cancels. An inherited property can only be deleted from the viewer of the tag that declares it. On a
list item, `d` removes just that occurrence.

To declare a project list, use a type such as `list<integer>`. The item types are `string`, `boolean`, `integer`,
`number`, `tag` and `reference`. For example, a tag can declare and supply an ordered list like this:

```yaml
schema: 1
tag-definitions:
  review:
    color: "#4477aa"
    properties:
      scores: {type: list<integer>, allowed-values: [1, 2, 3]}
    fields:
      review.scores: [2, 1, 2]
```

For a list declared on a format tag, place the same qualified `fields` mapping under that tag in `tag-extensions`.

In the property viewer, choose `List` as the value type, then choose its scalar item type. For example, choose `String`
to create a `List<String>`. If you select `Fixed options`, Ardent saves the values you enter as both the allowed choices
and the starting items, in order. List properties show their items in square brackets, such as `[#urgent, #review]`. An
empty list shows `[]`. Unfolding the property shows its current items one per row. To inspect the choices, press `p` on
the property and unfold `allowed-values`. Removing an item from the property keeps it available in the picker.

Unfold the list to select its items. Press `a` to add the first item to an empty list. An edit on an inheriting node
keeps its own copy of the sequence. Duplicates retain their positions. Each item must satisfy the property's choices.
Saving an empty required list leaves an error until you add an item. For a creation argument, enter a JSON array, such
as `[2,1,2]`. A Reference list follows its targets when they move. If several items in a Reference list lose
eligibility, edit or remove one and the picker prompts for each remaining unavailable item. Enter confirms each
correction. Ardent writes the list once all items are eligible. Esc cancels the draft. A String list displays
marker-shaped text literally, even when the row is unfocused.

Ardent reserves the `system` namespace for built-in prototypes and value types. For example, `#system.node` is the
prototype for outline nodes. You can define a project tag named `#node` independently. Built-in properties use the same
prefix, as in `system.root.name`.

Use `base` for inheritance in tag definitions and `type` for data in member declarations. Update older declarations
manually before running `ardent sync`. Run `ardent update` to install the bundled plugins and install rebuilt versions
of any third-party plugins.

For projects that predate the `system` namespace, `ardent migrate-system-tags` updates project configuration and
host-owned `@tags` views, including detached entries. A plugin that stores tag IDs in its own files must migrate those
values itself.

Press `T` in the explorer or outline to browse all tags, including unused ones. Unfold a namespace such as `system` or
`markdown`. The Markdown format plugin and the markdown-task view plugin share the `markdown` group. Unqualified project
tags appear under `project`. Each group lists actions (`@name`), then properties (`⁘name`), then ordinary tags
(`#name`), alphabetically within each kind. Unfold an entry to see the properties it declares directly. Press `p` on a
property row to inspect its definition. A project tag inherits its marker through its base or contributing prototypes.
Press `p` on a tag to open its properties. Press `o` anywhere in the tag outline to unfold `project` and start a new tag
at the bottom of that group. Press `e` on a project tag to rename it. Press `T` or Esc in the tag outline to return to
the source selection. In a tag’s property viewer, select `tags` and press `a` to choose another prototype. Enter saves
the choice in the project configuration.

Press `S` in the explorer or outline to open **Project Settings** (`.ardent/config.yaml`). Press `S` again to open
**User Settings** (`$XDG_CONFIG_HOME/ardent/config.yaml`), then once more to return to your original selection. Esc
closes either settings outline directly. The project explorer stays available in both views. Opening a file from the
explorer leaves settings and opens that file. Opening User Settings shows the expected path if the optional file is
missing.

Each scope shows its own settings under `system` and the configured plugin names. In the example project, unfold `yaml`,
then `files`, to see its patterns. Press `p` to inspect a YAML node or `e` to edit a scalar with an `edit-action`.
Ardent validates the edited configuration before saving it to that file.

On a source node, press `t` and type a tag name with or without `#`. For example, typing `review` can offer both
`Create #review` first and `#reviewer` below it. Enter on the first choice starts creation. Select an existing tag and
press Enter to assign it. Select Create to define and assign the new tag together. Press Enter to accept the default
base `#system.tag` or select another tag. Esc cancels the draft. If the assigned tag leaves a required value missing,
press `E` to find the node and edit the property.

Unfold a node's `tags` row to edit its directly assigned tags. Press `d` on a tag to remove its assignment, or `a` on
the list or anywhere inside it to append a tag. Removing a tag hides the properties it alone provides. Reapplying it
shows their saved values again. Required tags continue to come from the node's declarations.

Renaming a project tag in the tag outline updates its assignments, base links and saved property values. Deleting the
definition with `d` opens a confirmation dialog showing how many other places use it. Esc cancels. Confirming removes
those links and the tag's saved values, including values hidden on nodes that once carried it. A tag whose base referred
directly to the deleted tag gets base `#system.tag`. Creating a tag with the deleted name starts with fresh values.

With `replace(this)` a property follows its provider until you edit it on that entity. Press `x` on a writable property
in the viewer or inline to clear its value. A cleared inherited property stays unset when the provider changes. Save a
value with `e` to take ownership of it, even if the value is `0`, `false`, `""` or `[]`. Clearing `show-when-empty`
restores the visibility rule for a missing setting. Source properties support `x` only when their format can remove the
property.

In the Inspector, open a project or node-local property declaration and edit `default` with `e`. Press `x` on that row
to remove the explicit default and use the type's default on the next request. Neither operation changes existing
values. Readers sharing a project must support the schema 1 `default` key before you save it.

Press `x` (`@unset-value`) on the `formula` row to use only local values. Press `r` (`@restore-value`) there to inherit
the formula again. Either change takes effect immediately and preserves every receiver's contribution. On a writable
project field, `r` removes the receiver's override, including a previous clear. Ardent stores local values in `fields`
and records explicit absence in `owned-empty`. During text entry the editor keeps its usual key bindings.

A project tag can omit its color. Press `x` on its color row to use the normal styling for uncolored tags, or `e` to
choose a new RGB color. The Boolean property setting `inline` and the action setting `enabled` always have values.

When a referenced node moves or changes its name, sync updates its path in saved values, named child defaults and fixed
choices. This includes choices nobody has selected. Ardent keeps the target fingerprints in the owning view entry or in
the project's `config.yaml` under `refs`. Keep that metadata in version control so sync can recover the same targets
after a cache rebuild. Fixed String choices keep their exact text, including text that looks like a reference. If a move
or deletion is interrupted, run `ardent sync`. It finishes the tag view updates using the fixed String declarations in
effect when the action began.

If you are switching from an earlier development build with a pending operation, run `ardent sync` with that build
before updating. Its recovery record identifies the exact file revisions that build approved.

If a previously referenced node disappears outside Ardent, sync keeps its last known address and fingerprint. You can
continue working and sync other changes while the reference is orphaned.

When you delete a node in Ardent, its saved references become orphans. Their markers take the form
`@[#deleted/<deletion-id>/<former node path>]`. The marker and its `status: deleted` record identify that deletion, so a
link to a deleted list item stays distinct from a link to the next item that takes its place. View entries anchored to
the deleted node keep their fields and declarations under the same orphan address.

Every entity inherits an optional String `description` from `#system.root`. Describe a custom tag in its project
definition and a property in its member declaration. To describe an individual node, add `system.root.description` to
its anchored entry’s `fields`. Each description belongs to that entity. Every property's base defaults to
`#system.property`, which inherits from `#system.tag` and declares `type` and `inline`. Its inherited `show-when-empty`
setting defaults to true. Actions use the same lookup. For example, `@set-property` has base `@system.action` and
inherits the declaration for `final` from `#system.tag`.

Plugin tag IDs take the form `namespace.local-name`. Packages can share a namespace. For example, the `markdown` and
`markdown-task` packages declare different tags in the `markdown` namespace. Set `namespace` in the package’s
`plugin.yaml` to choose it. A package that omits the setting uses its package name. Use the declaring tag's full ID in
YAML. The editor uses the shortest name that identifies the property on that node. For example, if a computed property
and the Markdown task view both supply a deadline, the stored property’s full ID is `markdown.task.deadline`. The editor
can distinguish it as `task.deadline`. If a tag inherits from an uninstalled format, sync preserves its assignment until
the package is available. You can still browse files from installed formats.

The entry's anchor follows the node through sync, just like the deadline entry. To try other assignments, edit the
project YAML by hand.

Ardent holds the project lock while it checks and saves a property. If two Ardent sessions edit the same deadline, the
first save wins and the second session keeps its draft and reports the conflict. When you edit the view YAML in an
ordinary text editor, Ardent can detect changes made before its final check. If the text editor saves between that check
and Ardent’s atomic replacement, Ardent can overwrite the text editor’s change.

When you reorder checkboxes in Ardent, their deadlines move with them. For source edits outside Ardent, sync keeps the
deadline at its node path while that path exists. If a heading or file rename removes the path, sync looks for the
checkbox’s fingerprint and saves the recovered path. When the checkbox moves to another file, its entry moves to that
file’s view, even while the plugin is disabled. Sync fills in a missing entry ID or creation time when it reads an
otherwise valid entry. If a move is interrupted, the next sync uses a receipt in `.ardent/.view-moves/` to finish it,
even after you clear `.ardent/cache/`. Property saves to either view file resume after sync recovers the move.

Sync checks the destinations before removing entries from the source view, even when other entries stay behind. It also
checks both views before clearing a move receipt. Wait for sync to finish before saving view files in another editor. A
save after the last check can overwrite a moved entry.

If a view changes during recovery, sync keeps the receipt and reports the two files. If one copy still matches the
receipt, sync can identify the entry by ID. If both copies changed, compare the views to find the conflicting entries.
Keep the version you want in one view, preserve its ID and remove only the extra copy. Then run `ardent sync` again.

The outline colors labels by node kind and marks the selected row with `>`. The packaged Rust plugin highlights
keywords, strings and comments. The Markdown plugin highlights headings, inline code and code blocks. Files opened with
a scanner-only plugin have a plain source preview and the same navigation keys.

| Where | Default keys | Action |
| --- | --- | --- |
| Outline or Source | Ctrl+h | Focus Explorer. |
| Explorer | Ctrl+l | Return to the last focused right pane. A newly opened file starts in Outline. |
| Outline / Source | Ctrl+j / Ctrl+k | Move down to Source / up to Outline. |
| Explorer, Outline or Source navigation | Shift+Tab | Switch between Explorer and the last focused right pane. |
| Outline or Source navigation | `m` | Reduce the other pane to a single labeled horizontal line. Press again or focus its minimized neighbor to restore the split. |
| Explorer or Outline node | Space / `z` | Toggle one branch in place / collapse the entire tree. |
| Explorer or Outline node | `j` / `k` | Select the next / previous visible entry or node across nesting levels. |
| Explorer or Outline node | `h` / `l` | Fold / unfold the selected branch in place. |
| Outline node | Up / Down | Select the previous / next visible node. |
| Outline node | Right / Left | Expand or enter a branch / collapse or go to its parent. |
| Explorer | Enter | Toggle a directory or open the selected file. |
| Outline node | `]` / `[` | Select the next / previous sibling, skipping descendants. |
| Outline node | Alt+j / Alt+k | Move the selected subtree down / up one sibling immediately. The moved node stays selected. |
| Outline node or Source | Tab | Open the selected node’s inline properties and select the first row, or close the list. If an inline draft is open, Tab from Source returns to it. |
| Outline node | `e` | Open the editor for the node’s primary source action, when available. |
| Outline node or Source | `p` | Open the selected node’s property list. Closing it returns to the originating pane. |
| Outline node | `o` | Start an inline draft for a permitted child type. |
| Outline node | `d` | Confirm deletion of the selected subtree when permitted. |
| Outline node | `A` | Browse the source actions available on this node. |
| Explorer, Outline or Source | `E` | Toggle the error outline for the open document. Unfold a node to see its invalid properties. |
| Explorer or outline | `C` | Inspect commands grouped by provider. |
| Outline node, inline property or property list | `>` | Open the command menu for the selected node or property. |
| Source outline | `r` | Preview a semantic rename on a granted identifier. |
| Outline node, inline property or property list | `:` | Open the message bar. Type `>` for commands or ask a question about the selection. |
| Outline node | `G` | Open or resume the Ask agent modal. |
| Property viewer or inline property | `o` | Declare a property on the inspected node or tag. |
| Property viewer or inline property | `a` | Append an item to the selected or enclosing writable list. |
| Property viewer, writable list item | `e` / `d` | Edit or remove this item. |
| Property viewer | `l` / `h` or Right / Left | Unfold a value / fold it or move to its parent. |
| Property viewer | Tab / Shift+Tab | Toggle the selected group or the group containing the selected property / toggle all groups with separators. |
| Action list | `j` / `k` or Down / Up | Move through the list. Use `l` / `h` or Right / Left to unfold or fold an action. Press `q` or Esc to return to the outline. |
| Selected type or individual tag | `t` / Esc | Inspect the tag definition / return to the selected tag. |
| Selected property | `p` / Esc | Inspect the declaration / return one level. |
| Property rows (inline or modal) | `j` / `k` or Down / Up | Move one row down / up. Press `e` on a writable row to edit it. |
| Source | `h` / `l`, `j` / `k` | Move the read-only cursor by character or by wrapped screen row. |
| Source | Ctrl+u / Ctrl+d | Move up / down half the visible source height. |
| Source, Outline or Explorer | Page Up / Page Down | Page through the passage or displayed diagnostics. |
| Property rows or navigation | Esc | Leave property rows, or close the document and return to Explorer. |
| Property navigation | `q` | Close all inspection levels and return to the selected node. |
| Explorer, Source or outline node | `q` | Quit Ardent. Ctrl+c quits from any context, including during a save. |

Press `>` to see which commands apply to the selection. For example, on a Rust impl that permits new functions, choose
**Create** (`>system.create`) to start an inline draft. On a declaration that supports semantic rename, choose
`>rust.rename` to enter a name and review the edits. If no commands apply, the message bar tells you.

Type parts of the title or qualified ID to filter the menu. The search ignores case. Plain `j` and `k` enter text. Move
with Ctrl+j/Ctrl+k or Down/Up, erase with Backspace and run the highlighted command with Enter. Esc closes only the
menu, leaving the same row selected. To change the opening key, set `outline.run_command` or `properties.run_command`
under `browser.keymap`.

Shortcut hints start hidden each time you launch the browser. Press `?` while navigating to show or hide them for the
session. The focused Outline or Source pane, the property viewer and the action list show hints on their last content
lines, one space in from the left. In a text field, `?` enters a question mark.

Collapsing a tree selects the nearest visible ancestor if it hides the current selection. Folding a directory in
Explorer keeps the open document on screen. Focus shortcuts preserve your reading position and any unfinished draft.

When you save a tracked file, change your user configuration, or install, repair, or remove a user plugin, the browser
runs sync in the background. You can navigate or quit while it waits for the project lock. If the watcher cannot read a
path, the message bar shows a warning and other files stay available. Changes to Git ignore rules also update the file
list. If the project loses its `.ardent/` directory, the browser exits and reports the missing project file.

You can start typing a question with `G` while the outline loads. If a property picker is still loading choices, it
shows the keys you type and applies them when the choices arrive. Press Esc to cancel the lookup and discard those keys,
or Ctrl+C to quit. When opening a single file with `ardent browse <file>`, press `q` or Esc to quit during loading, even
after typing navigation keys.

After you press `S`, Ardent holds input for the requested settings file while it loads. Esc cancels the request and
discards that input. If an edit needs confirmation, wait for the warning and press Enter to confirm. Ardent ignores
confirmation keys typed while it counts affected entries.

Ardent runs terminal input and subprocess I/O on one Tokio runtime. A bounded group of workers reads files, compiles
plugins, scans source and computes highlights and properties. A request waiting for the project lock, a busy scanner or
a reply lets its worker run another request. A format plugin handles one call at a time, so two requests for the same
format can still delay each other.

On quit, Ardent restores the terminal before it waits for cleanup. It can interrupt a running WebAssembly scan without
discarding the last good structure. Native compilation and filesystem calls already in progress can delay process exit.
Ardent stops and waits for the language servers and agent subprocesses it started. If you quit during a save and the
source reaches disk but sync fails, Ardent reports the failure after restoring the terminal and exits with an error. Fix
the reported problem and run `ardent sync` without repeating the edit. If you quit with a minimized dialog, Ardent also
reports any write failure you have yet to see, including which files changed in a partial workspace edit.

The bottom message bar reports errors, including errors from open dialogs. After a property edit, the viewer keeps the
node’s action list visible while Ardent checks which actions are available.

Press `A` on a node to see its source actions. When a plugin offers a workspace action, select it, enter its arguments
and press Enter to preview. Press `l` to expand the step. Files and targets start folded. Expand a file to see its
targets. Under each target, the range gives the starting line and column, followed by the old and new text. Use `j` and
`k` to select rows, `h` to fold a file or target, and `l` to unfold it. Press Esc to dismiss the preview and keep the
original files.

After a refresh, the browser keeps the selected node if its node path still exists. It also keeps your place in the
source preview if the selected passage is unchanged. In the explorer, `!` marks a file with a scan error. Open it to
read the full message in the bar below the panes. Focus Explorer and use Page Up or Page Down to read longer project
diagnostics. The browser shows the file error until the file parses again, then returns to the previous node if it still
exists.

### Run a command in the message bar

In a project, press `:` on a node or a property, then type `>`. The dropdown directly above the command line lists the
same commands as the `>` menu for that selection. You can run them without signing in to an agent. A property offers
only its own commands.

Type part of a title or name to narrow the list. Use Down/Up or Ctrl+j/Ctrl+k to choose a suggestion. Tab replaces the
token at the cursor and keeps the other arguments. It can complete a qualified command name, a permitted child type or a
declared value. For example, type `>creat`. Enter does nothing while the name is incomplete. Press Tab to get
`>system.create`, then type a space to see child types.

For a creation flag with `=`, place the cursor before `=` to complete the flag name or after it to complete a declared
value. For example, Tab expands `--dec` to `--declared-type` in both `--dec="Result<u32, E>"` and
`"--dec=Result<u32, E>"`. The type stays intact.

Enter runs the exact name you typed. You can use the last part of a name if it identifies one command here. Case
matters. If several commands match, Ardent lists their qualified names. An unknown name or invalid argument leaves the
line open for correction. Esc discards the draft and returns to the same row.

- On an eligible Rust impl, type `>create rust.fn --name reset` or `>system.create rust.fn --name reset` and press Enter
  to open the Actions review. With `>create`, choose a type if several are available. With `>create rust.fn`, the inline
  draft asks for the name.
- On a declaration that supports semantic rename, `>rust.rename` asks for the new name. Use `>rust.rename calculate` to
  review the edits directly. Press `y` to apply or `n` to cancel.
- On a writable date, `>nextDate` advances the selected date by one day. Use `>datetime.previousDate` to go back one
  day. This works inline and in the property modal.

Separate arguments with spaces. Double quotes keep spaces in one argument, as in
`>create markdown.checkbox --content "Read the tide gauge"`. Inside quotes, use `\"` for a quote and `\\` for a
backslash. `""` supplies an empty string. Commands still check the values and ask for missing inputs.

### Review a proposed edit

Ardent checks and applies source changes. A successful edit does not guarantee that the program compiles. After a
refactoring, you or your agent should run the project’s build and tests.

Create and Rename use the same Actions window. For Create, you can start with `o`, the Actions list, the command menu or
the message bar. Enter submits the draft for review. The file stays unchanged until you approve.

Press Right or `l` to unfold the step. Use `j` and `k` to move between rows. Unfold `argument` to inspect the new
child’s properties. Select a multiline value and press `v` to read it. Unfold the file and target rows to compare the
old and new text. Use the approval key shown in the footer (normally `y`) to apply the edit, or press `n` or Esc to
cancel.

### Create a Rust function

Run `ardent` in `examples/`, open `rust/shift_log.rs`, expand `mod log` and select `mod morning`. Press `o`, choose
`rust.fn`, enter `reset` and press Enter to preview. Press `y` to create `fn reset() {}` inside `morning`. The outline
selects the new function and the bottom bar confirms creation for one second by default. To try an associated function,
select `impl Entry` under `mod log` and repeat. Escape discards a draft. The message bar at the bottom shows progress
and errors. If the name already exists in this block, the bar shows the reason, Source stays visible, and the name stays
selected for correction. If the function was written but sync failed, fix the reported problem and press the Create
child key again to retry sync. Until the retry succeeds, the command menu and command line hide Create for that file.

When a plugin offers several child types, type part of the full tag name in the dropdown and press Enter to see which
properties need values. The Rust plugin offers this action on inline modules and inherent implementations. An external
declaration such as `mod morning;` has no body to edit. The two implementation types, `rust.inherent-impl` and
`rust.trait-impl`, inherit from `rust.impl` and keep the structural kind `impl`. Inherent implementations and trait
declarations offer functions, associated constants and associated types. On a trait implementation, creation adds an
outer attribute or a doc comment.

Scripts and agents can discover and run the same action in the example project:

```sh
cd examples
ardent action list 'rust/shift_log.rs#mod log/mod morning'
ardent action run 'rust/shift_log.rs#mod log/mod morning' create-node rust.fn --name report
```

Use `ardent action list --with-revision NODE` when a script pauses between discovery and execution. Its first line
prints `revision TOKEN`. Pass that token to `ardent action run --revision TOKEN NODE set-property visibility pub` or to
a `create-node` action. To remove an eligible node and all its descendants, run
`ardent action run --revision TOKEN NODE delete-node`. The command takes no action arguments and prints the surviving
parent's node path. Ardent rejects the edit if the source, owning format, or installed component changed.

To rename a Markdown heading in a project, edit its `name` in the Inspector or use `set-property`. To review the change
first, use the digest from the preview.

```sh
ardent action preview 'notes.md#Plan' set-property name Design
ardent action run --digest DIGEST 'notes.md#Plan' set-property name Design
```

Check the source diff and the resulting node path, `notes.md#Design`. The notes show which assignments and stored values
follow the heading, which entries will reattach at its new node path and which views and declarations need new
references. Long values appear as counts. Approval covers their full contents. If two tag assignments would land on the
same node, including a child supplied by a tag, resolve the conflict before renaming the heading.

Discard the preview to cancel. Ask for a new preview if another editor changes a file the rename would replace or adds a
reference to the old or new node path. This includes a restored reference that already has the destination's fingerprint
and confirmed status. When an entry moves between views, approval covers both files, even if the destination file does
not exist yet. This includes comments and references that follow the heading by fingerprint after an external rename. A
change to the resulting children or assignments also requires a new preview. A reference to an unrelated list item in a
separate view leaves approval valid.

If a stored path has disappeared, Ardent checks other tracked files before it treats a fingerprint match as unique. The
preview includes declaration references that follow the heading. If several nodes match, Ardent marks the chosen match
as unconfirmed and keeps the previous path. View plugins check the proposed values using the backlink order after the
move. If a plugin stores the first backlink's summary, the rename saves the new summary even when the entry has no
direct link to the heading. The preview shows field changes alongside reference updates. If a backlink follows a heading
you moved in another editor, the preview shows both the stored anchor and the new node path. This also applies when you
rename a parent after moving or renaming one of its children outside Ardent.

Ardent may read all tracked outlines when a stored view uses an enabled plugin or when an affected entry has an anchor
or reference in another file. A missing local reference with no stored fingerprint needs only the local outline. If you
remove a reference from a comment, the old record in `refs` does not follow the heading. If a stale record already
points to the new node path, the preview includes its removal so the renamed heading has no false backlink.

Adding an unrelated view leaves approval valid. Sync still reports a broken backlink summary. Fix it before renaming a
heading if the rename changes that entry or reads its summary, even through another summary. An existing summary error
on an unrelated entry can wait, even when both entries share a view. If another editor changes either entry in a file
the rename will replace, preview again. A broken plugin manifest also blocks the rename when it protects an affected
view.

Ardent fills in missing entry IDs and creation times and checks that it can save and reopen each affected view. A rename
checks duplicate IDs on entries it changes and on entries that supply the backlink summaries it reads. Unrelated
duplicates wait for the next sync, even if they share a file with an affected entry.

If a plugin reads backlinks, Ardent checks which entries supply them even when their saved references are missing or out
of date. A heading you moved in another editor can change which backlink comes first. So can a link that a plugin adds
to a field. Ardent uses the same outlines and matching rules as sync to find these entries. The preview includes the
changes needed to save the resulting summary. If the stored summary is already correct, Ardent still moves entries
needed to keep that order. A changed anchor fingerprint or an unrelated reference that needs repair in the same entry
can wait for sync. Neither change alone makes Ardent rewrite the entry or its backlink providers.

The preview identifies each entry that gets an ID, gains a creation time or changes position. It shows the file, anchor
and original position (counting from 1), including entries that shift when a neighbor gets an ID. Saving a view rewrites
its YAML and can remove comments.

For a duplicate ID, review lists every entry that keeps the ID and each replacement. If several entries must stay as
they are, Ardent warns that the conflict remains. Fix those entries before syncing again. Preview again if an owner
appears, disappears, moves or changes its anchor.

Preview again if a plugin changes which entries get IDs or creation times, or changes the order of backlinks. Repeating
a preview with unchanged inputs gives the same entries the same IDs. The clock can advance between previews. Later steps
in an approved plan use the IDs and creation times from the first step that supplied them.

Ardent checks permissions, format ownership and preconditions again before writing. If an ignore rule hides a file a
precondition reads, Ardent stops the rename. A change to a value used only by a rule can still pass that check. If a
time condition makes the rule read a new input during the final checks, retry the edit so Ardent can verify that input.

A direct property edit stays available even if the heading or an owner of a reference has errors. You can repair one
property at a time, with or without preview. A command that requests the rename requires a valid target and valid owners
of every entry and declaration it changes. Both paths can save an edit that introduces a new error. Check the error
outline after saving.

If the source changed but refresh failed, run `ardent sync` to finish the saved rename. Ardent saves the planned
configuration and view contents in `.ardent/.pending-reorder.yaml` before writing the source. Sync verifies the complete
plan and keeps the same declaration targets, entry IDs, creation times and order even if you have cleared the cache. If
another editor changed a pending file, sync names the file and keeps both the edit and the recovery record. If the
rename stopped before replacing the source, sync discards the plan and keeps later view edits. Finish recovery before
switching to an older Ardent version.

When a whole view moves to a new file, Ardent copies its permissions and extended metadata. If the metadata differs
before Ardent removes the original, sync keeps both files and names them. Compare the files before retrying. To keep the
original's metadata, move the new copy outside the project and run `ardent sync` again. Ardent recreates the destination
from the saved plan and the original file.

If Ardent stops while removing a view, run `ardent sync`. Sync checks the saved original in `.ardent/.workspace-moves/`
before it resumes the rename. If another file now occupies the original path, sync keeps both files and reports the
saved copy's location. Move the newer file aside, run sync again and compare your changes with the recovered view. Keep
the private directory intact until recovery finishes.

The recovery record can hold up to 64 MiB, including the contents of every file the rename replaces after saving the
source. If the record exceeds that limit, Ardent stops before changing the source. A rejected rename leaves nothing for
sync to finish.

To reorder a permitted subtree, choose a direction and sibling together from `ardent action list --with-revision NODE`.
For example, in the examples project, use the revision printed for the second item in `notes.md`:

```sh
ardent action run --revision TOKEN 'notes.md#list.1/item.2' move-node before 'notes.md#list.1/item.1'
```

The move prints the resulting node path and revision. Use `after` to place the subtree immediately after its sibling. In
Outline, use Alt+j or Alt+k for an adjacent sibling, or expand `@move-node` in the action list and press Enter on a
placement. You can press Alt+j or Alt+k repeatedly. Ardent uses the new position of the moved node for each step.
Deadlines, tags, restrictions and references stay with their nodes when positions change. An earlier revision or preview
expires if the move exchanges numbered paths with different saved entries or incoming references, even when the source
bytes are identical. If a move committed but sync failed, run `ardent sync` or retry sync from the outline.

To move a Markdown section to another parent, select its heading and choose `@move-node into a new parent` in Actions.
Type to filter the destination node paths, choose one with the arrow keys and press Enter to review. Ardent keeps the
written heading levels. It adds a blank line when an underlined heading would absorb the previous paragraph. It omits
parents that would cause another section to change its place in the outline. For example, to move `## Usage` from Guide
to Manual in another tracked file, use the digest from the preview in the second command.

```sh
ardent action preview 'a.md#Guide/Usage' move-node into 'b.md#Manual'
ardent action run --digest DIGEST 'a.md#Guide/Usage' move-node into 'b.md#Manual'
```

For Rust, select a module-level function, struct, enum, constant, static or type alias and choose `>rust.move` from the
command menu. Choose an inline module or the file root of another module in the same crate. The hosted agent can propose
the same move. For example, ask it to move `src/lib.rs#mod engine/fn reset` into `src/control.rs`. Its action is
`@rust.move` with the destination node path as its only argument.

Review the caller changes, imports and any changes to visibility before approving. Only the declaration and its
descendants move. Dependencies and implementation blocks stay in place. A public path change can break callers outside
the project. Move requires a language server that can verify bindings in both versions of the workspace. If Ardent
cannot establish module ownership, resolve a use or obtain a required property grant, it stops before writing. You
cannot move a module or move a declaration into another crate.

To move a trait method, associated type or associated constant, select its declaration on the trait. For example, move
`src/lib.rs#trait Engine/fn reset` to `src/lib.rs#trait Control`. Review the declaration, each explicit definition and
any caller changes together. Ardent keeps the implementation blocks, even when empty. It can update
`Engine::reset(&motor)` and replace a private import of `Engine` with `use crate::Control as _;` for `motor.reset()`. If
the module also calls `motor.start()` on `Engine`, Ardent keeps the original import. If the last use disappears and the
caller needs no new import, the preview can include removal of the old private import. Ardent checks imports in nested
modules separately. A call to `crate::Engine::start(&motor)` already names the trait and needs no import. If the
destination trait lives in a private module, Ardent can use a public re-export visible to the caller.

When the default or an override crosses a module boundary, Ardent can qualify a call such as `helper()` as
`crate::engine::helper()`. The helper stays in place. Review any change to its visibility before approving.

Every type that implements the source trait needs a matching implementation of the destination trait, even if it
inherits the default. Ardent compares the type’s generic arguments separately from the trait’s. Extra destination
implementations can inherit that default. For example, if `Circle: Shape` declares
`fn is_empty(&self) -> bool { self.area() == 0 }` and `Shape` supplies `area`, you can move `is_empty` to `Shape`. The
destination picker and the agent show which circles keep an override, which inherit the default and which other shapes
gain it. You choose only the destination trait.

Move leaves bounds and supertraits unchanged. It stops if it finds that a caller needs a stronger bound, a default calls
a method available only on the source trait, a trait object would become invalid or another call would become ambiguous.
Move also stops if a call would switch implementations, even when both use the same default method. For a generic call,
Ardent must be able to verify the trait arguments. For example, `Reader::read(self)` in a default method must not switch
from `Reader<u8>` to `Reader<u16>`. Ardent can also refuse a move if rust-analyzer omits a helper’s const arguments.
Ardent distinguishes two types named `Key` in different modules. Renaming a trait parameter from `T` to `Value` still
allows a helper to receive `Wrapper<Value>` in place of `Wrapper<T>`. You cannot move an override on its own or create a
missing implementation with Move. Check public trait changes for callers and implementations outside the project.

You can also move one method or associated function to another inherent `impl` block for the same type in the same
crate. For example, select `src/lib.rs#impl Engine.1/fn reset` and choose `src/lib.rs#impl Engine.2`. Ardent keeps the
first block even if it becomes empty. Calls such as `engine.reset()` and `Engine::reset(&mut engine)` keep their
targets. Within a module, Move keeps existing imports and call paths. Across modules, review any changes needed for
field access or imports.

The blocks must have equivalent generic arguments and bounds. A trailing comma in `Engine<Item,>` makes no difference.
If you move a constructor from `impl<T> Engine<T>` to `impl<Item> Engine<Item>`, the preview changes `fn new(value: T)`
to `fn new(value: Item)`. Only uses of the enclosing parameter change, including raw spellings such as `r#T`. If a
method repeats an `impl` bound such as `where T: Clone`, Ardent can verify that bound within the same module. When you
move a method across modules, Ardent can rename the parameter and qualify a trait path in the same clause. For example,
`where T: Bound` can become `where Item: crate::Bound`.

Ardent refuses the move if a name would refer to a different declaration or if it cannot verify the correspondence. It
checks for conflicts even when Rust allows different spellings of the same name, such as `'b` and `'r#b`. Renaming a
lifetime leaves loop and block labels alone, even if they share its spelling. A function without callers must pass the
same checks.

Rust Move reads `Cargo.toml` to identify targets and local dependencies. It leaves the manifest unchanged. Ardent
follows Cargo library and binary targets, including binaries in `src/bin/`, and ordinary Rust module declarations. A
binary’s entry point must stay at the crate root. You can still move a method or associated function named `main`.
Ardent also checks whether a module doubles as an example, integration test, benchmark or build script. You cannot move
declarations from these shared files. When a type moves, `Self` in its implementations continues to refer to that type.
Ardent stops if module ownership is ambiguous, a module overrides its path, or conditional compilation controls the
source or destination module. It also stops for macros or conditional compilation in the selection, a grouped import it
would need to split, or a name conflict at the destination.

If only the moved code uses a simple private import, Ardent can remove that import from the original module. It keeps an
import that another caller still uses. A glob import such as `use crate::*;` can prevent Ardent from checking which
names the original module still needs. Review stops if Ardent cannot verify the remaining uses or resolve an attribute
such as a derive macro. Ardent also stops if a glob would gain or lose the moved declaration or a dependency whose
visibility changes. This check also covers tracked targets that depend on the library, including the package’s own
binaries.

A repair can replace the last use of a module import or move the only call that needs a trait import such as
`use traits::Value as _;`. Ardent blocks the move if it would leave either import unused. It also checks for conflicts
with local bindings. For example, a module that contains `fn count_items(count: usize)` cannot receive a static named
`count`.

Ardent checks tuple constructor access and the fields that existing struct updates need after a type moves. It rejects a
move that changes access to a tuple field. It also rejects positional field access, tuple struct patterns, shorthand
fields and struct updates such as `Model { a: 1, ..old }` when moving the code that uses them. These forms can require
access to a field without naming it.

Ardent checks the types of parameters, return values, constants, statics and fields. For example, a helper can return a
public type through a private alias. A caller that never names the alias can still move. If the underlying type or a
trait in a return type such as `&dyn Hidden` becomes inaccessible, Ardent blocks the move even when the caller discards
the result. It also stops if it cannot verify access or if the server resolves a queried use outside the tracked
project.

Rust Move uses both your language server and a worker bundled with Ardent. The worker starts on demand and keeps a
separate rust-analyzer index for the session. It checks which declarations callers and dependencies refer to before and
after the move. If a method needs wider visibility, the worker checks whether any existing call would switch from a
trait method to that method. It also checks access that has no name in the source, such as a private field copied by
`Alias { ..old }`. If either check fails, Ardent stops the move.

Ardent checks which modules would lose access to a struct, enum or field. A caller can lose access to a private type
just by storing a function that returns it, as in `let f = control::get;`. In an affected module, a macro, conditional
compilation, an unresolved alias or a missing child file can prevent verification. Ardent then leaves the files
unchanged. A macro in a sibling module that never had access does not by itself block the move.

Ardent checks ordinary builds and test builds separately. A test can use an import that the move would leave unused in
an ordinary build. Ardent blocks that move. It also checks local consumers, including unit tests that use development
dependencies and packages that may use a local Cargo patch.

An unrelated platform check or an import such as `use std::fmt::*;` need not prevent a move. If a feature or platform
condition could hide a caller or change an affected import, Ardent reports what it could not verify and leaves the files
unchanged. If a fresh check finds different callers or dependencies, review the move again.

The worker uses the Rust files and Cargo manifests in the review. It does not run Cargo, build scripts or procedural
macros, or load the standard library and external crates. A move that depends on information it cannot resolve may be
unavailable. Preview does not compile the project. For example, a default method that returns `*self` from `&self` can
stop compiling if the destination trait lacks the source trait’s `Copy` bound. Run the project’s build and tests after
applying the move.

A hosted plan can edit a caller before moving the declaration. If an earlier step renames a file, initializes saved
properties, deletes a subtree or remaps node paths, review the move in a separate plan after that step.

The CLI also accepts `create` and `delete`. To edit source content in scripts, use `set-property system.node.content`.

The list includes `create-node rust.fn` alongside the other child types permitted at this location. Listing reads the
current source and tag assignments without updating project structures or views. A successful run prints the new node
path. Creation rechecks the source and tag permissions and preserves the surrounding bytes. Ardent serializes its own
edits and checks again just before replacing the file. An external editor can still write between that final check and
replacement.

When creating a Rust item, Ardent checks names already declared or explicitly imported in the selected scope. If it
cannot resolve an explicit import from the current file, it reserves that spelling for both types and values.

A named Rust field needs a name and a type. If the project also requires `review.priority`, you can supply that value
explicitly or leave it for later. Approval writes any explicit priority to the field's anchored entry in `@tags.yaml`.
If creation is interrupted, run `ardent sync` to finish recovery. If a file has changed in the meantime, sync reports
the conflict and preserves both files. Changing the tag view after preview, even to add a YAML comment, requires a fresh
approval.

Use named flags after the child type in both the CLI and the command bar. For example, on a Rust struct where the
project declares an integer property `stats.count`, these commands add a field named `items` with a count of 32.

```sh
ardent action run 'state.rs#struct State' create-node rust.field --name items --declared-type u32 --count 32
```

```text
>create rust.field --name items --declared-type u32 --count 32
```

Flags can appear in any order. Write `--note=` for an empty value or `--note=--literal` for a value that starts with
`--`. Run `ardent action run NODE create-node --help` for usage. After the child type, `--help docs` assigns `docs` to a
property named `help`. Use the advertised flag for each format input. For stored properties, a short name must identify
one writable declaration, including optional system properties. Use `--review.priority 3` if several tags declare
`priority`. To set a property on a new descendant, prefix it with the relative node path. For example,
`create-node rust.union --name Bits --field-name count --declared-type u32 --count/review.priority 3` sets the priority
on the field named `count`. Use the field's node path here, even when the format calls its role `first-field`. Omit a
property to keep its inherited value.

In a flag name, write `\=` for an equals sign in the node path. For a child named `note=ops`, enter
`--note\=ops/system.root.show-when-empty=true` in the command bar. In a shell, quote the flag as
`'--note\=ops/system.root.show-when-empty=true'` to keep the backslash. The first unescaped `=` starts the value. For
example, `--note=a=b/c` sets the new node's note to `a=b/c`.

If a format input is missing, the CLI error and the terminal help show its flag, qualified property and owner. For
example, `--field-name (system.root.name on first-field)` means you can supply `--field-name count`.

Run `ardent action preview NODE create-node rust.fn` to see missing format inputs. Each `input` gives the flag name
without the leading `--`. Repeat your flags when continuing a preview. Pass `--scope SCOPE` before `create-node` to
require the same source, format, catalog and parent tags. Once the format has its inputs, Ardent scans the proposed
source and checks stored values against the nodes it produced. An unknown path, ambiguous name, duplicate assignment or
invalid explicit value stops the edit. If a stored value fails validation after you answer a prompt, the command bar
reopens with your flags and answers so you can correct it. You can fill in missing project properties later.

Before approving, check the `notes` in the CLI preview or unfold the action in the terminal. Each stored change shows
the full node path, the qualified property name and the value Ardent will write. For example,
`store review.priority = 3 on "state.rs#struct State/items"` shows which field will receive the integer `3`. Ardent
omits inherited values.

To apply a reviewed edit, pass `--digest DIGEST` before `create-node` on `ardent action run` and repeat the same values.
Ardent checks the proposed edit again before writing. If the file's tag view has changed, preview again even when you
supplied only format inputs. If a link uses a numbered node path, preview again when the linked file changes or the
nodes change places. For example, two sections can each contain an identical `Summary` heading. Swapping the sections
changes which summary `Existing.2/Summary` selects. This check also covers links in free text and lists of references.
If the project configuration, destination tag view, linked source or an assignment supplying a link changes during
preparation, Ardent stops before saving the new node or its tag view. Preview the edit again. If another file contains a
tag assignment with the same fingerprint, Ardent checks that its owner still exists. You can proceed without a sync when
the owner is still there.

### Recover an interrupted workspace edit

Ardent stages replacement text under `.ardent/cache/tmp/`. Before exchanging a file, it moves the completed replacement
into a private directory under `.ardent/.workspace-moves/`. The same directory tree holds captured module sources. This
lets sync verify an interrupted exchange even after you clear the cache. After sync records the result, it removes the
verified backup. The files and their staging directories must share a filesystem. Ardent checks each destination before
publishing the first file. If the filesystem cannot replace a file while preserving a concurrent save, Ardent stops and
names the file.

If Ardent stops while applying an approved workspace edit, run `ardent sync` in the same project under the account that
approved it. Sync checks `.ardent/.pending-workspace-edit.yaml` against private verification data for that account. It
checks which files it published. If you restored the original text of a published file, sync reports the undo as a
conflict and keeps your text. Before it writes a pending file, sync checks that the original source, project scope,
action grant and resolver inputs still match the approved edit.

For a subtree move, sync uses the approved path mapping to transfer saved entries to the receiving file and repair
references in other views and project settings. A new view file inherits the source view’s permissions. Move stops if
the permissions of the views that send and receive entries are incompatible. Keep the private approval until sync
finishes these writes. If a move committed and the outline failed to refresh, run `ardent sync`. Submitting the move
again would request another edit.

For a Rust move or rename, sync asks the language server to resolve the original declaration and its references again
before each remaining write. Rust moves also repeat the worker checks. For a module rename, sync also checks which file
and directory moves reached disk. It preserves an occupied destination and reports the conflicting path. If the server
cannot use that text, or a new caller changes the approved scope, sync keeps the pending edit for review.

If another editor changes a pending file or adds a caller, sync identifies the changed inputs and reports which
replacements and moves reached disk. To keep the current files, run `ardent action abandon-workspace-edit` under the
approving account. This withdraws permission for the remaining writes and preserves both the published replacements and
your edits. Run `ardent sync` to refresh the outline, then preview any further changes. The same command can withdraw
your approval if the project copy of the record was lost.

An older approval may lack per-file progress, or cleanup may have removed the staging data for an interrupted write. If
sync cannot tell whether a pending file was restored, it preserves the files. Abandon the approval and preview the
remaining edits again.

Ardent keeps the recovery record private and adds `/.pending-workspace-edit.yaml` to the project's `.ardent/.gitignore`
when needed. Inside a Git working tree, approval uses Git to verify that the record is ignored and absent from the
index. If every replacement reached disk and only sync failed, fix the reported sync error and run `ardent sync` again.

### Create a field or a checkbox

Select a braced Rust struct and press `o`. A menu opens at the value of `child-type:`. Type `rust.fi` or `#rust.fi` to
highlight `#rust.field`. Enter selects it. Esc closes the dropdown. Enter the field name, press Tab, enter its declared
type and press Enter to preview, then `y` to create. You can submit just the name first. The next form asks for the
type. In a text field, Alt+Enter inserts a line break. Press `v` on a multiline value in the review to read it. On a
tuple struct, the format supplies the name. When creating a union, the form identifies which name belongs to the union
and which belongs to its first field.

Open `markdown/shift-log.md` in the example project and select the list under Evening shift → East ladder. Press `o` and
choose `markdown.checkbox`. Enter `Read the tide gauge` and press Enter to preview. Press `y` to create and select the
new unchecked item. Press `A`, unfold `@set-property`, choose `checked`, and enter `true`. Press Enter to preview the
new value and Enter again to apply it.

### Ask the agent about a node or property

Install Codex CLI on your path. Ardent checks that its app-server can run a read-only session with local commands and
web search disabled. In the outline select an inherent Rust impl, press `:`, type “add a function called reset with
return type u32 here” and press Enter. On first use, complete Sign in with ChatGPT in the browser. Codex manages this
login in `$XDG_DATA_HOME/ardent/codex` (by default `~/.local/share/ardent/codex`) and reuses it on later requests.

The first nonblank character in the message bar determines what Enter does. A leading `>` always starts a command. You
can ask “Why is x > y?” directly. To send a literal example such as `>create rust.fn --name reset`, press `G` on a node
and type it in the Ask agent modal.

On an inline property or in the property modal, press `:` and ask “Why is this overdue?” The agent receives the owning
node path and the qualified property name, such as `⁘issue.due`, even on a read-only row. Esc returns to the row.
Follow-ups and clarification answers keep the original target after you move. To ask about a different property or the
node itself, select it and start a fresh question with `:`.

The agent sees the outline, including children supplied by tags. It can read complete project files, including callers
and tests without an outline. Git ignore rules, project exclusions and nested-project boundaries apply. Ardent rejects
reads of files with multiple hard links. It can send source read for the request to the signed-in model. Local shell
commands are disabled.

For a read-only question such as “What does this function return?”, the agent answers in the modal. To request an
implementation, select a Rust file or inline module and ask “Implement a factorial function here.” The agent proposes
the signature and body together. Each step explains its choices, such as how the return type represents overflow. Ardent
places bare Rust body code on indented lines inside the function before you review it.

When you submit the request, Ardent uses the latest observed revision of the selected node's file. If the node has
disappeared, select a node and start a new request. If the agent asks a question, type your answer and press Enter.

The question opens a modal labeled with its target, such as `Ask agent: notes.md#list.1`. Its input accepts follow-ups,
including a literal colon. Page Up and Page Down scroll through the turns labeled **You** and **Agent**. Esc returns to
the outline. A reply that arrives while you browse appears in the transcript, with a notice in the message bar. Press
`G` to return to that exchange. To ask about another node, select it and submit a fresh question through `:`. The
transcript marks the new target and keeps earlier turns until you close the browser. While editing a bar question, Tab
opens the current conversation and keeps the draft and cursor for your return. If a request is pending, Enter leaves the
draft in the bar and shows the pending target. During planning, `q` cancels the request. At a clarification, Esc keeps
your answer for later and Ctrl+G cancels the request. After an edit finishes, `q` dismisses the outcome. Reopening the
conversation lets you type a follow-up.

If Ardent cannot finish sending a message to the local Codex process within 30 seconds, it stops that request and
reports the error. This limit applies to sending each message. The agent can take longer to answer.

The agent previews an action with its arguments. If the host requests a property, it returns the declaration and the
node that needs it. For `create-node`, the only action argument is `child-type`. The new function's name belongs to
`system.root.name` on that function. After the agent supplies the outstanding values, it can propose the verified edit.

To define a project tag, ask the agent to create `#bug` with base `#issue`. The agent can list available bases and
preview the supplied properties. Review the proposed name, base and property values before approving. If a reference
changes targets, or a file containing a numbered target changes, Ardent asks for a fresh review. The new tag appears
under Project in the tag outline. The request creates the definition without assigning it to the selected node.

When the agent previews a new node or project tag, Ardent remembers the files its links point to. If one changes before
the agent submits the proposal, Ardent identifies the file and asks for a fresh review. The agent can still use a link
to a node that an earlier step in the same plan creates or edits.

Ardent previews each step against the source produced by the previous step in memory. Review and cancellation leave the
files untouched. The review lists one numbered step per edit. As in the outline, `>` marks the selected row in the left
margin. Every step starts folded. Press `l` to unfold a step. Use `j` and `k` to move between its `target`, `action`,
`using`, `reason` and `argument` rows and the next step. A step that uses earlier results lists them in order, for
example `⚬ using: step 1, step 2`. For a creation step, unfold the `argument` row to see the fields that initialize the
new node. A function body or multiline argument shows its line count. Select it and press `v` to read it in the
scrollable text viewer. Action IDs start with `@`, as in `@rust.rename`. A reason that exceeds the row width ends in
`…`. Select any `reason` row and press `v` to read it in full. Esc returns to the selected row. If the terminal is too
small to show both a step and the approval question, resize it before accepting. Press the acceptance key shown in the
footer (normally `y`) to apply the whole plan, or Esc to dismiss. If you bind `y` to navigation, the footer shows a free
function key for approval. Ardent writes and syncs each approved step and rechecks that its target is eligible under the
current project rules. Pressing `q` during execution returns to the outline while the edit finishes. Press `G` to see
its outcome. If a later step fails, the modal identifies the completed edits. In the reset example, the second step uses
the function created by the first, producing `fn reset() -> u32 {}`. A third step can use that result to set visibility.

When a step saves a link to a numbered node in another file, later steps can still edit that file. Ardent tracks the
positions after each step. If an outside edit changes those positions, review the plan again.

Cancelling a plan stops any remaining steps. It leaves completed edits in place. If publication stops between files,
check the reported paths and run `ardent sync` to recover the pending edit. If the edit committed and only sync failed,
fix the reported problem and retry sync. Repeating the action would request another edit.

For a sibling move, the agent plan names the selected subtree and the sibling it will go before or after. Approval
executes that exact placement. A later step can use the move result to edit the same node at its new path.

When a plugin offers a workspace action, expand the step to inspect each replacement and each source and destination
path. Use `j` and `k` to inspect each range and its old and new text. Fold a file or enclosing node with `h` and unfold
it with `l`. A target labeled `(no enclosing node)` groups edits by location within that file. Later steps see the
source that earlier steps would produce. For example, a rename preview includes a caller introduced by an earlier step.
If a separate step edits a file that a module rename moves, review the steps separately.

A semantic rename grant on a declaration covers its resolved callers in the project's source scope, including files
without a format plugin. A replacement in an excluded file rejects the entire rename. Adding a caller while the preview
is open requires fresh review, even when every displayed line still matches. A rejection before publication leaves the
source intact. For a failure after publication starts, see
[Recover an interrupted workspace edit](#recover-an-interrupted-workspace-edit).

An agent can also propose deleting a Rust item or a Markdown section. The plan shows the node path and says that the
deletion includes all its descendants. Approving the plan authorizes that deletion. A later step can use its result to
act on the surviving parent. For example, after deleting a method, the agent can create a new method in the same impl.

Press `p` on a node to see its properties. The first group, which includes the root properties, stays visible and has no
separator. For inherited properties, the viewer checks the node’s type first, then its directly listed tags in order.
Each property appears under the first one that supplies it. On `fn observe #review` in `examples/rust/gauge.rs`,
`issue.priority` and `review.priority` both appear under `#review`. Press `t` on the `#review` reference to open its
definition with its own groups, including `#issue`. Unfolding the same reference in place shows the same properties in
the same order, without separators. The function’s `children` row lists fixed children such as `params` and `body`.

Use `j` / `k` or Down / Up to select a property or a group separator. Press Tab on a property or its open separator to
fold that group. The cursor moves to its separator, which shows the group name followed by `...`, such as `#review...`.
Press Tab again to reopen the group. The cursor stays on the separator. Shift+Tab folds all groups with separators if
any are open and moves the cursor to its group’s separator if folding hides the selection. Press Shift+Tab again to
unfold them. Only the top level of the current property viewer has separators.

Each action row shows its name and description, such as `@set-property: Sets a source property on a node.` In the action
menu, press `l` to read the full description or path and `h` to fold it again. In the property viewer, unfold a long
node path with `l`, then use Page Down and Page Up to read across it.

To inspect what a tag grants, select a function, press `p`, select its `base` row and press `t`. Expand `actions`,
select `@set-property` and press `p` to open the action's properties. Unfold `arguments → property → allowed-values` and
press `p` on `visibility` to inspect the declaration of `rust.vis-item.visibility`. Esc returns to `visibility`. Its
granting tag is `rust.vis-item`. The same list includes `return-type` from `rust.fn` and `name` from `system.root`. In a
`@create-node` action, select a child type under `arguments → child-type → allowed-values`. Press `p` to see the
choice's `enabled` setting and granting tags. Press `t` or unfold the choice to see the child type's definition. Press
`p` on the `child-type` argument itself to inspect its value type, required flag and allowed values. Choose a child type
in the action picker to see the properties it needs.

Press `q` to return to the outline, then `A` to browse the selected node's actions. Use Right to unfold `@set-property`,
select `return-type` and press Enter to open its editor. For creation, unfold `@create-node` and press Enter on the
child type to start its draft. Enter on either group leaves the list as it is, even with a single choice. The list
identifies the target and arguments for each choice. Once you choose a property, the `value` argument shows that
property’s description when one is available. Unfold an argument to read its type, required flag and any allowed values
or constraint. While entering a creation field, use Page Down and Page Up to read help that extends beyond the bottom
bar. Press Left to fold or `q` to close. To change the shortcut, bind `outline.show_actions` in your keymap.

To delete a Rust item or Markdown section, select it in the outline and press `d` (remap `outline.delete` to change this
key). You can also press `A`, select `@delete-node` and press Enter. Review the node path. If the confirmation spans
several pages, use Page Down to reach the final page. Press `y` to remove that node and all its descendants, or `n` or
Esc to cancel. When deletion renumbers the remaining siblings, references to those siblings follow their new paths.
After sync, the outline selects the surviving parent, including a parent that has become empty. If its visibility
setting hides empty nodes, it disappears when you move to another node. Structural types inherit `delete-node` and
`move-node` from `#system.node`. The picker offers it when the format can remove the subtree atomically and deletion is
enabled on the selected node. Disabling deletion on a child still allows its parent to be deleted with all its
descendants.

To edit a Rust signature, select the function and press `p`, or use Tab to select its first inline property. Select
`return-type`, press `e`, enter `u32` and press Enter. On a free function, you can set `visibility` to `pub(crate)` the
same way. The editor uses the same granted `set-property` action as an approved agent plan. A trait method inherits its
visibility, so its visibility row is read-only. Inspect `visibility` under
`@set-property → arguments → property → allowed-values` in its property viewer to see `enabled` set to `false`. The same
action is enabled on a free function and on the static `EAST_LADDER`. On either node, select `visibility` in the
property viewer and press `e` to change the modifier. To turn it off for the selected node, edit its `enabled` row to
`false`. Set it back to `true` to allow visibility edits again. The action list and hosted agent can show disabled
choices. All callers enforce the setting when an edit starts. If sync finds several possible destinations for a moved
node, its restrictions apply to the original candidates until you confirm the anchor.

The `#system.root` prototype grants `set-property system.root.name`. The `edit-action` property on `#system.node`
selects that action as the default single-line edit. Select a named Rust declaration such as `fn observe` and press `e`
to change its written identifier. The trait declaration, callers and other references keep their spelling. Fixed
children such as `params` and `body` have no writable name.

For `fn reset(mut count: u32) {}`, expand `params`, select `count` and press `e`. The single-line editor contains the
source name. You can also press `p` on the parameter and edit its `name` property. Both use `set-property name` to
update the declaration. References in the body keep their spelling. To change the type, press `p` on the parameter,
select `declared-type` and press `e`. To allow reassignment of the parameter, set `binding-mutable` to `true`. For
example, `buffer: &mut Vec<u8>` becomes `mut buffer: &mut Vec<u8>`. The reference type keeps its spelling.

On a method, select `params → self` and press `e`. Enter a receiver such as `self`, `&self`, `&mut self`, `&'a self` or
`self: Box<Self>`. The outline keeps `self` selected. In the property viewer the same edit appears as `receiver-form`.
An agent can propose `set-property receiver-form` or `set-property binding-mutable` on the corresponding parameter.

In the outline, select a written function’s `body` and press `e` to edit the text inside its braces. If an empty body is
hidden, open that function’s property viewer and expand `children → body`. Set the child’s `show-when-empty` property to
true. Close the viewer, select the newly visible `body` in the outline and press `e`. Alt+Enter inserts a newline in the
standard editor or Vim Insert mode. The source pane and editor show the body between the outer braces. Start top-level
statements at the left margin and indent nested blocks normally. Enter saves the draft at the method’s indentation in
the file. Select the function to see its signature and braces. A bodyless signature has no editable body.

Press `p` on a node to inspect its `edit-action`. This is the action that `e` opens in the outline. In the YAML service
example, `port` shows `@set-property system.node.content`. Both `services` and `item.1` have an empty `edit-action`, so
pressing `e` there leaves the outline in place. Disabling the selected action also clears the property on that node.
Inspect the type tag to see its default. Individual properties such as a Markdown checkbox’s `checked` keep their own
editors in the property viewer.

### See progress on a Markdown checklist

Run `ardent` in `examples/`, open `markdown/shift-log.md`, and expand **Evening shift → East ladder**. The list row
shows `[2/3]`. Check “Copy the late reading when the spray clears.” and the same row shows `[3/3]` after refresh.

Press `p` on the list. The `label` row shows the same text as the outline. Move the cursor onto `label` to see the
template supplied by `#markdown.list`.

```text
$label [${checked-count}/${item-count}]
```

On any interpolated string property, moving the cursor onto the row shows the authored text. Moving away shows the
resolved value. All Markdown lists inherit two integer properties from `#utils.check-counter`. `item-count` counts
direct children with a checkbox marker. `checked-count` counts the checked ones. Open either property with `p` to see
its CEL formula. You can also open the property under `utils → #utils.check-counter` in the tag catalog. Plain bullets
leave both counts alone. A nested checklist has its own counts, and a list with no direct checkboxes keeps its ordinary
label.

To share a calculation across nodes, declare a property on a tag and apply the tag to those nodes. In a node formula,
`node` is the receiving node, `children` contains its immediate children, and `descendants` includes all levels in
source order. The same node compares equal through either collection. For example, `children.all(c, c in descendants)`
is true even when a child has an invalid property. Comparing nodes reads no fields. Compare their `properties` maps
explicitly to compare values.

An inline `formula` reads integers and Booleans from `node.properties` with their declared types. The older `computed`
syntax reads them as text. For example, when a node displays priority 8, use `node.properties.priority + 1` in an inline
formula or `int(node.properties.priority) + 1` under `computed`. Both yield 9.

If a tag declares `name`, its formulas read that property with `node.properties.name`. Use `node.name` for the node's
intrinsic name. A node with no assigned or required tags can omit `tags` or store `tags: []`. Only the explicit list
makes `has(node.properties.tags)` true in that case.

The Markdown counter uses `computed`. It counts a child when `'utils.checkbox.is-checked' in c.properties` and counts it
as checked when `c.properties['utils.checkbox.is-checked'] == 'true'`. A formula can also read source properties such as
`node.properties.content` and stored fields through the node's `views` map. Use `in_section` to skip descendants of
nested headings. For example,
`descendants.filter(n, n.in_section && "markdown-task" in n.views && n.views["markdown-task"].exists(e, has(e.deadline))).size()`
counts nodes in the current section that have a stored Markdown task deadline.

On a checkbox with one deadline, these CEL formulas read its typed value. For a stored date of `2028-02-28`,
`nextDate(node.properties["markdown.task.deadline"]).date` returns the string `2028-02-29`.
`previousDate(nextDate(node.properties["markdown.task.deadline"]))` returns the original `datetime.DateTime`. Each
operation moves one calendar day, preserves the time field and leaves the stored entry unchanged. Check
`"markdown.task.deadline" in node.properties` before reading an optional deadline. An invalid date or two entries
supplying the same property cause a typed read to fail. A template such as `Due $deadline` reports the same problem. The
preceding presence count still uses the original entries.

In a Markdown document, `markdown.headingLevel(node)` returns a heading's depth from 1 to 6. The Markdown plugin reads
the heading marker, including the underline on a setext heading. Select a heading, press `p`, select `level`, and press
`p` again to see this formula. To count second-level headings in a section, use
`descendants.filter(n, n.kind == 'heading' && markdown.headingLevel(n) == 2).size()`.

A tag can set `system.node.label` to a formula or a string template. In a template, `$label` gives the ordinary outline
label and `$name` gives the intrinsic name. Use `${checked-count}` for a property name containing a hyphen and `$$` for
a literal dollar sign. An empty label uses the ordinary outline label. The inspector shows any formula diagnostic on the
affected property.

### Label a YAML sequence item

Run `ardent` in `examples/` and open `yaml/services.yaml`. Expand `services`. The first item shows `item.1: api`, and
the second shows `item.2`. Expand the first item and select `name` to preview `name: api`. Both mappings have a `name`
field. The project explicitly assigns its `#service` tag to the first item and saves that assignment under
`.ardent/views/yaml/services.yaml/@tags.yaml`. Reopen the file to see the same labels.

Select the first `port` and press `e`. Change `8080` to `9090` and save. You can make the same edit in the `content` row
of the property inspector. The key and any trailing comment stay in place. Editing a quoted value opens its decoded
text. The enclosing `services` sequence, empty collections and aliases have no scalar edit.

The example project declares `#service` in `.ardent/config.yaml`.

```yaml
tag-definitions:
  service:
    color: "#32828a"
    tags: [utils.li, utils.labeled]
    fields:
      utils.labeled.key-name: name
      system.node.label: '${item-label}: ${key-value}'
```

`#utils.li` defines `index` with the CEL formula `listPosition(node)`. It counts list items under the same parent from
one. Inspect `index` to see its formula. The tag builds `item-label` with `$name.$index`. A Markdown list with one item
has the intrinsic name `item`, the ordinary label `item` and the displayed label `item.1`. Its node path ends in
`list.1/item.1`.

`#utils.labeled` reads the scalar content of the direct child named by `key-name`. The project chooses `name`. For
another file, it could choose `port` to show `item.1: 8080`. The lookup follows the key even if you move it within the
mapping. The shared formula uses `children.filter(c, c.name == node.properties['key-name']).only().properties.content`.
Ardent’s `only()` helper requires exactly one match. If the key is missing, appears twice or names a collection, the
first item shows `item.1` and the browser reports the failed property. CEL formulas can also use positions. Here
`children[0]` is the first direct child, `port` in this example.

To show the first child’s name on each node tagged `summary`, declare `first-key` as a string on the tag. Under the
tag’s `computed` key, set `summary.first-key: {formula: 'children[0].name'}`. The node’s `system.node.label` template
can then use `${first-key}`.

YAML mapping keys retain their spaces. For example, `"a b"` and `"a  b"` keep distinct node paths when reordered.

Sequence paths follow the item position. Insert `- name: proxy` before the first service and the path to `name: api`
changes from `yaml/services.yaml#services/item.1/name` to `yaml/services.yaml#services/item.2/name`. The `#service`
assignment still points to `item.1`, so the first item now shows `item.1: proxy` and the second shows `item.2`.

A single document can start with `---` and keep the path `yaml/services.yaml#services`. Append a second document with
its own `services` key and the entries move to `yaml/services.yaml#document.1/services` and
`yaml/services.yaml#document.2/services`. Remove the second document to restore the original path.

### Customize browser keys

Add a `browser` section to your personal `$XDG_CONFIG_HOME/ardent/config.yaml` (by default
`~/.config/ardent/config.yaml`). Reopen the browser to apply changes. For example:

```yaml
schema: 1
browser:
  property_editor: vim
  message_hold_ms: 1000
  dropdown_visible_rows: 7
  keymap:
    focus:
      explorer: Ctrl+Left
    outline:
      next: [j, n]
    source:
      next: n
    properties:
      compose_agent: ";"
```

`dropdown_visible_rows` sets the maximum number of suggestions shown at once. It defaults to seven and accepts positive
integers up to 65535. A small pane shows fewer rows. Typing filters the full list and scrolling reaches every match.

`message_hold_ms` sets how long the bottom bar shows a creation confirmation, in milliseconds. It defaults to 1000. Set
it to 0 to hide confirmations. Validation errors stay visible while you correct them.

This keymap maps Ctrl+Left to Explorer, binds both `j` and `n` to the next visible Outline node, and moves down one
wrapped row with `n` in Source. It opens the message bar with `;` on inline and modal properties. Put these settings in
your user configuration. Ardent reports an error if a project’s `.ardent/config.yaml` contains a `browser` section. Each
entry replaces all default keys for that action. Omitted actions retain their defaults. Keys can be printable
characters, named keys such as Space or PageDown, or chords such as Ctrl+Left and Shift+Tab. Ardent treats Ctrl+i as Tab
and Ctrl+m as Enter when matching shortcuts and checking for conflicts. If your terminal sends Backspace or Enter for
Ctrl+h or Ctrl+j, choose distinct keys for `focus.explorer` or `focus.source`.

To bind a punctuation character, use the symbol you type, such as `?`. If your terminal also reports Shift, an explicit
`Shift+?` binding takes precedence over `?`.

If you previously bound `j` to `outline.next_sibling`, move that binding to `outline.next` to use visible-row movement.

The [bundled keymap](crates/ardent-tui/default-keymap.yaml) lists every configurable browser action and its default
keys. Copy the entries you want to change into your personal keymap. Use `[]` to leave an action unbound. If you already
use `:`, `G` or `E`, your personal binding takes precedence in that context. Set `outline.show_errors`,
`explorer.show_errors` or `source.show_errors` to change the error outline shortcut in that pane. Set
`outline.compose_agent` and `properties.compose_agent` independently to change the message bar shortcut. Set
`outline.ask_agent` to change the Ask agent shortcut.

You can reuse a key in different panes. A conflict within one input context produces a diagnostic in the message bar and
restores the built-in controls for that session. For example, assigning Ctrl+h to both `focus.source` and
`focus.explorer` makes the destination ambiguous in Outline.

### Edit a property with Vim keys

With the `vim` preset, a blank text field opens in Insert mode so you can type a name or value immediately. Pressing `a`
on an unrestricted integer list lets you type the next number and press Enter to save it. A field that already contains
text opens in Normal mode. The editing status shows `NORMAL` or `INSERT`. Press `h` or `l` to move one character left or
right within the line. Use `w`, `e` and `b` for the next word start, word end and previous word start. Use `i` to insert
before the cursor, `I` at the first nonblank, `a` after the cursor or `A` at the end. Type `d` or `c` followed by a word
motion to delete or change its text. Use `x` to delete the character under the cursor, or `r` followed by a character to
replace it. Esc cancels a pending replacement. Inline fields and multiline editors use a block cursor in Normal mode and
a vertical bar in Insert mode.

For example, to replace a stored deadline, open its writable row with `e`, press `I` to enter Insert mode, and use
Delete to remove the old date. Type `2026-12-04`, press Esc to return to Normal, then Enter to save. In a text value
starting with `pay bill`, `cw` on the first character lets you replace `pay` and keeps the following space. From that
same position `dw` removes `pay ` and leaves `bill`. Esc cancels a pending operator. Esc from idle Normal discards the
draft. Enter submits from either mode. Select `property_editor: standard` for direct text entry and Esc to discard.

### Choose browser colors

Create `themes/` under your Ardent user configuration directory and save this example as
`$XDG_CONFIG_HOME/ardent/themes/catppuccin.yaml`. The default path is `~/.config/ardent/themes/catppuccin.yaml`. The
same file is available to every project.

```yaml
schema: 1
source:
  heading: "#E6BB70"
  comment: "#8DAA90"
outline:
  heading: "#80BBFF"
  fn: "#B694F6"
```

The `source` keys are `keyword`, `string_literal`, `comment`, `heading` and `code`. For `outline`, use the exact node
kind, such as `fn` for a Rust function or `heading` for a Markdown heading. Quote each six-digit hex color. Omitted
entries use the built-in foreground. Theme files can contain up to 1 MiB.

Add `theme: catppuccin` alongside `schema: 1` in your user `config.yaml` to select it everywhere. Set `theme` in
`.ardent/config.yaml` to select a different installed theme for one project. To switch while reading, change that name
to another theme's filename stem. You can switch themes or edit the active theme even while a project sync is waiting
for its lock. If you save an invalid selector or palette while reading, the message bar shows the error and the browser
keeps your place and its last usable colors. Correct the setting or theme file to clear the error. A missing theme also
leaves the last usable colors on screen.

Remove the project selector to use your user setting. Remove both selectors to restore the built-in palette. You can
keep your installed themes in either case.

### Supported outlines

The outline of a Markdown file holds headings, paragraphs, lists and their items, code blocks, block quotes, tables, and
front matter. A heading contains the blocks after it, up to the next heading of the same or a higher rank: `## Usage`
ends a `### Details` section. The text of a list item is part of the item, so its paragraphs are not separate nodes.

The outline of a Rust file holds its items and their members. Items are modules, impl blocks, traits, functions,
structs, enums, unions, constants, statics, type aliases, `macro_rules!` macros, and extern blocks. Members are fields,
enum variants, and the functions, constants, and types of traits and impl blocks. The label of an item is its keyword
and its name, such as `fn run` or `impl Display for Engine`. Expand an item to see its outer attributes and doc comments
as `attribute` and `doc-comment` children. You can delete one child or delete the whole item. Deleting the item removes
ordinary comments between its first annotation and the declaration. Ordinary comments above the first annotation
survive. Inner attributes and doc comments appear under their enclosing scope. `use` declarations, macro calls, and the
statements in a function body are not nodes.

Format support (how to parse Rust, Markdown, and so on) and views (complexity, comments) come from **plugins**. A format
plugin receives source bytes and returns outline nodes or an error position. Query-based plugins package tree-sitter, a
grammar, and the outline query together. A view plugin stores or computes view entries.

### Example: comments and backlinks

A developer uses the comment plugin to leave a comment on a Rust function: "This function contradicts @foo and also
function @bar."

- The comment is a view entry. Its anchor attaches it to the function.
- `@foo` is a reference to one section of a Markdown spec document.
- `@bar` is a reference to a function in a different source file.

When someone opens that spec section or the function `bar`, the backlink plugin shows the comment as a backlink. Ardent
therefore needs one addressing scheme that covers every node in the project, a reference syntax that a person can type,
and an index from each node to the references that point at it.

## Design decisions

Run `backlog decision list` to find the design decisions.

- Decided in decision-1: anchors and references address a node by its node path, such as
  `docs/spec.md#Sync rules/Renames`, and keep a fingerprint of its content to find it again after a rename or move. A
  reference in view content has the form `@[docs/spec.md#Sync rules]`.
- Decision 10 numbers generic labels in every node path, even a lone `paragraph.1`. Named siblings take positions only
  when their names repeat. A literal dot in a label is escaped in the path, so a heading named `Install.1` has the
  segment `Install\.1`.
- Decided in decision-2: every Ardent command first checks the tracked files for changes and re-scans the changed ones.
  The structure is a local cache; only stored views, the project configuration, and project plugins go into git.
- Decided in decision-4: the layout of `.ardent/` and the YAML schema of each file in it. Each YAML data file starts
  with a `schema` version. The specs `ardent-layout` and `ardent-schemas` in `openspec/specs/` give the details.
- Decision-3 defines view plugins and assigns reference resolution to the host. Decision-8 defines format plugins as
  WebAssembly components. A sync uses the format components for scanning and the enabled stored view components to
  validate view entries.
- Decided in decision-5, during M1: an outline query can give a node a `level`, and the node then contains the siblings
  after it up to the next one with the same or a smaller level. Markdown headings nest this way.
- [Decision-9](backlog/decisions/decision-9%20-%20View-plugins-contribute-read-only-dashboards-that-Ardent-draws.md)
  defines read-only dashboards. A view plugin supplies an outline, board, or table for Ardent to draw. Recent activity
  uses the host-written `created` time on stored view entries.

## Glossary

Use these terms with these meanings in code, specs, and tasks.

| Term          | Meaning                                                                                   |
| ------------- | ----------------------------------------------------------------------------------------- |
| source file   | A file in the user's project. Ardent reads it; the user owns it.                          |
| node          | One element of a source file's structure, such as a heading or a function.                |
| outline       | The tree of nodes for one source file.                                                    |
| node path     | The address of a node: file path, `#`, and node labels joined by `/`.                     |
| fingerprint   | A hash of a node's content without its label. It finds a node again after a rename.       |
| structure     | The stored form of an outline in `.ardent/`. A local cache that Ardent rebuilds.          |
| sync          | Re-scans changed source files and re-resolves links. Every command runs it first.         |
| view          | Extra data attached to nodes of an outline. A view plugin stores or computes it.          |
| view entry    | One item of a view, such as one comment. Its anchor attaches it to a node.                |
| anchor        | The link that attaches a view entry to a node or a range of a source file.                |
| reference     | A link written inside view content to a node anywhere in the project, such as `@foo`.     |
| backlink      | A reference seen from its target: the list of view entries that point at a node.          |
| format plugin | A plugin that scans files of one format and returns nodes for their outlines.             |
| view plugin   | A WebAssembly component that stores or computes a view, such as comments or complexity.   |

### Browser glossary

| Term | Meaning |
| --- | --- |
| pane | One of the browser's main areas, Explorer, Outline or Source. |
| message bar | The area at the bottom of the terminal that shows startup progress, messages and errors. Press `:` to type here. |
| command line | The message bar when its first nonblank character is `>`. |
| command menu | The list of commands available on the selected node or property. Press `>` on the row to open it. |
| Commands catalog | The read-only list of commands grouped by provider. Press `C` to browse it. |
| inline draft | The form in the outline for creating a child under the selected node. |
| property modal | The list of a node’s properties that opens with `p` on the node. |
| Inspector | The view of a selected declaration or value and its properties. |
| Ask agent modal | The conversation window with the target, transcript and a separate input for questions and replies. |

## Building

After each code fix, run only `just check-fast`. The fast command checks formatting, runs the core and terminal unit
tests, and exercises Markdown, Rust and YAML sync through the CLI. The full gate runs the live Rust workspace tests that
start `rust-analyzer` for moves, renames and recovery.

After the last fix, the maintainer runs `just check` manually. It checks formatting, runs Clippy and all workspace
tests, builds the binary, and tests the install and format recipes. Record the passing result in the task's final
summary. Cargo optimizes third-party dependencies in test builds because several tests use Wasmtime to compile the
bundled plugins from scratch. Ardent's own crates keep their debug settings. Run `just` to list all development
commands.

Run `just install` to install the release binary and bundled plugins. Cargo chooses the install root using its normal
configuration, including `CARGO_INSTALL_ROOT` and `install.root`. To override it, run `just install /path/to/root`. Add
the root’s `bin` directory to your `PATH`. Reinstalling refreshes the bundled packages.

To build and run directly with Cargo:

```sh
cargo build
cargo run -p ardent-cli   # the `ardent` binary
```

The [standalone object model](crates/ardent-model/README.md) resolves inherited values, declarations and their origins
in memory. Run `cargo run -p ardent-model --example ticket` to try it without an Ardent project.

`ardent-core` depends on `ardent-model` and adapts the document model, structure files and configuration.
`ardent-format` verifies packages and runs components in Wasmtime. [`ardent-eval`](crates/ardent-eval/README.md)
resolves typed properties, requirements and rules for the Inspector, sync and action checks. Its callers supply the
outline, declarations and provider inputs for each revision. Run `cargo run -p ardent-eval --example evaluate_ticket` to
see how a formula changes the ticket's priority. `ardent-actions` checks project Markdown heading edits and authorizes
each verified change once. The CLI owns file access, locks and recovery.

`ardent-cli` builds the `ardent` binary. `ardent-tui` handles keyboard navigation and draws the browser. A separate
guest workspace builds the release packages. See the
[guest build instructions](guests/README.md).
