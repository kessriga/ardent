# ardent-layout Specification

## Purpose

Defines where Ardent keeps each file in a project's `.ardent/` directory, what `ardent init` writes there, how the
project configuration selects plugins and tracked files, and where plugins live. Decision-4 defines the M1 layout.
Decision-8 defines the installed format package for TASK-12 and plugin selection for TASK-13.

## Requirements

### Requirement: Project root

Project commands SHALL find the nearest ancestor containing `.ardent/`, starting at the resolved working directory. Init
SHALL operate at the working directory. User package management SHALL work outside a project. Project-scope package
operations SHALL require a project. A lookup error other than a missing entry SHALL identify the path.

#### Scenario: Command in a subdirectory

- **WHEN** a person runs a project command in a project's `docs/` directory
- **THEN** the command uses the project root.

#### Scenario: No project

- **WHEN** someone runs `ardent plugin ls` or installs or removes a user package outside a project
- **THEN** the command uses the user installation.
- **AND** a project-scope operation there fails without creating a project.

#### Scenario: Directory reached through a symbolic link

- **WHEN** `/p/docs` links to `/data/docs`, only `/p` contains a project, and someone runs sync in `/p/docs`
- **THEN** sync reports that the directory is outside an Ardent project and writes nothing.

#### Scenario: Directory that cannot be searched

- **WHEN** the system denies access to a directory during project discovery
- **THEN** the command fails, names the path and writes nothing.

### Requirement: Source paths

Every source path in an Ardent file SHALL be relative to the project root and SHALL use `/` between its parts, on every
platform.

#### Scenario: Path on Windows

- **WHEN** Ardent tracks the file `src\engine.rs` on Windows
- **THEN** every Ardent file writes its source path as `src/engine.rs`

### Requirement: User data and cache

`.ardent/` SHALL hold user data in `config.yaml`, `plugins/`, and `views/`, and derived data only in `cache/`. Ardent
SHALL initialize `.ardent/.gitignore` with `/cache/`, `/.pending-workspace-edit.yaml` and `/.workspace-moves/`. Before
recording approval in an existing project it SHALL protect the record and captured sources from ordinary Git staging and
preserve the user's ignore rules. Only the approving user SHALL have access to the staged and published recovery record.

#### Scenario: Git status after a sync

- **WHEN** a sync has written structure files and the backlink index in a git repository
- **THEN** `git status` lists no file under `.ardent/cache/`

#### Scenario: A workspace write stops in an existing project

- **WHEN** an approved edit leaves a recovery record in a project initialized with only `/cache/` ignored
- **THEN** ordinary Git staging omits the private record and preserves existing ignore rules

#### Scenario: Clear the cache during a module move

- **WHEN** a module source is in private move storage and the user clears `.ardent/cache/` before restarting Ardent
- **THEN** the captured source remains in an owner-only directory under `.ardent/.workspace-moves/`
- **AND** sync can use the approved move record to recover it

### Requirement: Initial content

After the user confirms, fresh init SHALL create a schema-1 project configuration with explicit choices under `formats`,
`views` or `value_plugins` according to kind, default settings for new entries, and empty excludes. It SHALL write
`.ardent/.gitignore` with the line `/cache/`.

#### Scenario: No formats selected

- **WHEN** the user confirms the fresh checklist without selecting anything
- **THEN** the project contains only `.ardent/.gitignore` and `.ardent/config.yaml` under `.ardent/`, with empty format
  and view mappings.

#### Scenario: Files after init

- **WHEN** Markdown and Rust are installed and the user selects only Markdown
- **THEN** the project enables Markdown with default settings and its first sync skips Rust files.

#### Scenario: Shared installation in two projects

- **WHEN** two projects select Rust in init and only the user has Rust installed
- **THEN** both can sync Rust files using the same user package, and neither project gains a copy.

#### Scenario: Existing shared package

- **WHEN** a user enables an installed package with a different version or extra files
- **THEN** init preserves the complete installed package and enables it in the project.

#### Scenario: A selected package cannot be installed

- **WHEN** the user enables an installed read-only package while the release files are unavailable
- **THEN** init saves the selection without trying to install or refresh the package.

### Requirement: Init in an existing project

At an existing project root, init SHALL open the enablement picker and update the current configuration on confirmation.
It SHALL retain settings for entries that stay enabled and preserve unrelated configuration and project files. If it
cannot read a valid project configuration it SHALL report the problem and leave the project intact.

#### Scenario: Second init

- **WHEN** Markdown has custom file patterns and the user keeps it checked and enables Rust
- **THEN** both formats are enabled and the Markdown patterns and other project settings retain their values.

#### Scenario: File named .ardent

- **WHEN** the working directory contains a file named `.ardent`
- **THEN** init fails, identifies the path and preserves the file.

### Requirement: Init inside a project

When a parent directory of the working directory contains a `.ardent/` directory, `ardent init` SHALL fail with a
message that names the nearest such directory as the project root, and SHALL change no file.

#### Scenario: Init in a subdirectory

- **WHEN** a person runs `ardent init` in `docs/` of a project whose root contains `.ardent/`
- **THEN** the command exits with a nonzero status and a message that names the project root
- **AND** `docs/` contains no `.ardent`

### Requirement: Init write locations

Init SHALL write only project initialization files or changes to project enablement. It SHALL leave installed packages
in both scopes intact.

#### Scenario: Directory with source files

- **WHEN** someone initializes a directory that already contains Markdown and Rust source files
- **THEN** init preserves both files and creates only the project configuration and ignore file under `.ardent/`.

#### Scenario: User configuration already exists

- **WHEN** a person saves a selection while their user configuration and plugins already exist
- **THEN** init preserves the contents of the user configuration and all shared packages.

#### Scenario: Disable an installed plugin

- **WHEN** a user unchecks an enabled plugin in init and confirms
- **THEN** Ardent removes its configuration entry and preserves both the project and user copies.

### Requirement: Directories on demand

Ardent SHALL create `plugins/`, `views/`, `cache/`, and their subdirectories only when it first writes a file into them.

#### Scenario: First structure file

- **WHEN** the first sync after `ardent init` scans `src/engine.rs`
- **THEN** Ardent creates `.ardent/cache/files/src/engine.rs/` and writes `structure.yaml` into it

### Requirement: Structure file location

The structure file of a tracked source file SHALL be `.ardent/cache/files/<source path>/structure.yaml`.

#### Scenario: Rust file

- **WHEN** a sync scans `src/engine.rs`
- **THEN** its structure file is `.ardent/cache/files/src/engine.rs/structure.yaml`

### Requirement: View file location

The stored entries of one view for one source file SHALL be in `.ardent/views/<source path>/<view>.yaml`, where `<view>`
is the name of the view plugin.

#### Scenario: Comment on a function

- **WHEN** a person adds a comment with the `comments` view to `src/engine.rs#impl Engine/fn run`
- **THEN** Ardent writes the entry into `.ardent/views/src/engine.rs/comments.yaml`

### Requirement: Derived view file location

The output of a derived view for one source file SHALL be in `.ardent/cache/files/<source path>/<view>.yaml`.

#### Scenario: Complexity of a Rust file

- **WHEN** the `complexity` view computes entries for `src/engine.rs`
- **THEN** Ardent writes them into `.ardent/cache/files/src/engine.rs/complexity.yaml`

### Requirement: Backlink index location

The backlink index SHALL be `.ardent/cache/backlinks.yaml`. Ardent SHALL derive it from the view files only, and SHALL
rebuild it when it is missing.

#### Scenario: Deleted index

- **WHEN** a person deletes `.ardent/cache/backlinks.yaml` and then runs any Ardent command
- **THEN** the command rebuilds the index from the view files, with the same content as before the deletion

### Requirement: Cache can be deleted

Ardent SHALL rebuild every file in `.ardent/cache/` from the source files and the view files when the cache is missing.

#### Scenario: Deleted cache, unchanged sources

- **WHEN** a person deletes `.ardent/cache/`, changes no source file, and runs any Ardent command
- **THEN** the command rebuilds every structure file, derived view file, and the backlink index
- **AND** no view file changes

### Requirement: Empty files and directories

Ardent SHALL delete a view file that has no entries left, and SHALL remove each directory under `.ardent/views/` and
`.ardent/cache/files/` that becomes empty.

#### Scenario: Last entry deleted

- **WHEN** a person deletes the only entry in `.ardent/views/src/engine.rs/comments.yaml`, and `src/engine.rs` has no
  other view file
- **THEN** Ardent deletes `comments.yaml` and the directory `.ardent/views/src/engine.rs/`

### Requirement: Entries follow their anchors

A stored entry SHALL live in the view file, for its view, of the source file in its anchor path. When the source file in
an anchor path changes, Ardent SHALL move the entry into the view file of the new source file at the same sync.

#### Scenario: Node moved to another file

- **WHEN** a person moves `fn run` from `src/engine.rs` into `src/runner.rs` with the same body, and a sync runs
- **THEN** the anchor path of its comment becomes `src/runner.rs#fn run`
- **AND** the entry moves from `.ardent/views/src/engine.rs/comments.yaml` to
  `.ardent/views/src/runner.rs/comments.yaml`

#### Scenario: Source file renamed

- **WHEN** a person renames `src/engine.rs` to `src/core.rs`, and a sync runs
- **THEN** every entry anchored in `src/engine.rs` moves into the view files under `.ardent/views/src/core.rs/`

#### Scenario: Anchor path edited by hand

- **WHEN** an agent changes an anchor path in `.ardent/views/src/engine.rs/comments.yaml` to a node in `docs/spec.md`
- **THEN** the next sync moves the entry into `.ardent/views/docs/spec.md/comments.yaml`

#### Scenario: Orphan stays

- **WHEN** a sync cannot resolve the anchor of an entry, and the entry becomes an orphan
- **THEN** the entry stays in its view file, with its last known path

### Requirement: Plugin names

A plugin name SHALL start with a lowercase ASCII letter and contain only lowercase ASCII letters, digits, and hyphens.
The name `structure` SHALL be reserved. Ardent SHALL reject a plugin with an invalid or reserved name.

#### Scenario: Reserved name

- **WHEN** `.ardent/plugins/structure/plugin.yaml` exists, or `config.yaml` enables a view named `structure`
- **THEN** every Ardent command fails with a message that names the reserved plugin name

### Requirement: Format plugins in the configuration

`config.yaml` SHALL enable format plugins by name under `formats`. Ardent SHALL also run required format dependencies.
`files` and `prefixes` under a format SHALL replace the plugin's defaults; when a key is absent, the plugin's default
SHALL apply.

#### Scenario: Pattern override

- **WHEN** `config.yaml` lists `markdown` with `files: ["docs/**/*.md"]`
- **THEN** Ardent tracks `docs/spec.md` and does not track `README.md`

#### Scenario: Format not listed

- **WHEN** `config.yaml` lists only `markdown` under `formats` and no enabled plugin requires Rust
- **THEN** Ardent tracks no `.rs` file

#### Scenario: Prefix override

- **WHEN** `config.yaml` lists `markdown` with `prefixes: {spec: ["docs/**/*.md"]}`
- **THEN** the search prefix `spec` covers only Markdown files under `docs/`

### Requirement: View plugins in the configuration

`config.yaml` SHALL enable view plugins by name under `views`, as a mapping from the plugin name to its settings. Ardent
SHALL also run required view dependencies.

#### Scenario: View enabled

- **WHEN** `config.yaml` enables only `views: {comments: {}}` and comments has no dependencies
- **THEN** Ardent runs the `comments` view plugin and no other view plugin

### Requirement: Dashboard settings

In projects with the view host, Ardent SHALL read each enabled view plugin's dashboard settings from
`views.<plugin>.dashboards.<id>` in `.ardent/config.yaml`. Ardent SHALL pass only that dashboard's named fields to its
`render` call. Each value SHALL be text, a number, a boolean or a list of texts. The plugin SHALL validate its settings
and apply its defaults when fields are absent.

#### Scenario: Limit recent comments

- **WHEN** the project configures `views: {comments: {dashboards: {recent: {limit: 20}}}}` and opens recent comments
- **THEN** the host passes the numeric field `limit` with value `20` to the comments plugin's `recent` dashboard

#### Scenario: Dashboard uses its defaults

- **WHEN** the project enables the comments plugin with `views: {comments: {}}` and opens recent comments
- **THEN** the host passes an empty set of settings and the plugin applies its defaults

### Requirement: Patterns

Every pattern in `config.yaml` and in a plugin manifest SHALL use gitignore syntax, relative to the project root. A
pattern without `/` SHALL match at any depth.

#### Scenario: Pattern without a slash

- **WHEN** a format has the pattern `*.md`
- **THEN** it matches `README.md` and `docs/guide/intro.md`

### Requirement: Tracked files

Ardent SHALL track a file when the `files` patterns of exactly one enabled format match it, git's ignore rules do not
ignore it, no `exclude` pattern matches it, it is outside `.ardent/`, it is outside every nested project, and its path
is valid UTF-8. A nested project is a directory below the project root that contains its own `.ardent/` directory.

#### Scenario: Ignored by git

- **WHEN** `.gitignore` contains `target/` and `target/doc/notes.md` exists
- **THEN** Ardent does not track `target/doc/notes.md`

#### Scenario: Excluded

- **WHEN** `config.yaml` contains `exclude: ["vendor/"]`
- **THEN** Ardent does not track any file under `vendor/`

#### Scenario: Two formats match

- **WHEN** two enabled formats both match `notes.md`
- **THEN** the sync reports `notes.md` and the names of both formats
- **AND** Ardent does not track `notes.md`

#### Scenario: Path is not UTF-8

- **WHEN** a file matches a format pattern and its path is not valid UTF-8
- **THEN** the sync reports the file, and Ardent does not track it

#### Scenario: Nested project

- **WHEN** the project root holds `tools/.ardent/` and `tools/README.md`
- **THEN** the sync reports `tools/` as a nested project
- **AND** Ardent does not track `tools/README.md`

### Requirement: Format patterns match files

A `files` pattern SHALL match the path of the file itself. A file SHALL NOT match because a directory above it matches.

#### Scenario: Directory with the name of a format pattern

- **WHEN** the project holds `notes.md/image.png`
- **THEN** Ardent does not track `notes.md/image.png`

### Requirement: Ignore files above the project

Git's ignore rules SHALL include the `.gitignore` files above the project root up to the root of its git repository. No
`.gitignore` file outside a nested git repository SHALL apply inside it.

#### Scenario: Ignore file above the git repository

- **WHEN** `/work/.gitignore` contains `*.md`, `/work/repo/` is a git repository and the project root, and
  `/work/repo/README.md` exists
- **THEN** Ardent tracks `README.md`

### Requirement: Excluded directories

Ardent SHALL NOT read a directory that an `exclude` pattern matches.

#### Scenario: Unreadable directory under an excluded directory

- **WHEN** `config.yaml` contains `exclude: ["vendor/"]`, `vendor/secret/` cannot be read, and `vendor/lib/.ardent/`
  exists
- **THEN** a sync reports neither directory and exits with status 0

### Requirement: Plugin locations

For each enabled format, Ardent SHALL use the complete package at `.ardent/plugins/<name>/` if present. When that entry
is absent, it SHALL look under `$XDG_CONFIG_HOME/ardent/plugins/<name>/`. Both locations SHALL use the same package
format and verification rules. The release SHALL supply Markdown and Rust as separate packages. The CLI SHALL embed
neither plugin.

#### Scenario: Pinned Markdown plugin

- **WHEN** the project and user each install Markdown and the project package verifies at version `0.0.9`
- **THEN** a sync of `README.md` writes `format: markdown`, `format_version: 0.0.9` and the project component's digest
  into its stamp

#### Scenario: New project without installed plugins

- **WHEN** a new project enables Markdown and Rust and neither scope supplies either package
- **THEN** sync warns about both missing formats, scans zero files and exits with status 0

#### Scenario: Two projects share one package

- **WHEN** two projects enable Markdown, only the user installs it, and each project contains a `README.md`
- **THEN** each sync writes its own structure with the user component's digest
- **AND** neither project gains a copy of the package

#### Scenario: Remove a project pin

- **WHEN** the project Markdown package is removed and the user copy has the same version but different component bytes
- **THEN** the next sync scans the Markdown file again and records the user component's digest

#### Scenario: Broken project pin

- **WHEN** the project Markdown package is incomplete and the user has a valid copy
- **THEN** sync reports the project package error, retains the previous Markdown structures and exits with status 1

### Requirement: Plugin manifest

Each project plugin SHALL have a manifest `plugin.yaml` with `schema`, `name`, `version`, and `kind`. `name` SHALL equal
the name of its directory. `kind` SHALL be `format`, `view` or `value`. File names in the manifest SHALL be relative to
the plugin directory.

#### Scenario: Format manifest

- **WHEN** `.ardent/plugins/html/plugin.yaml` contains:

```yaml
schema: 1
name: html
version: 0.3.1
kind: format
component: format.wasm
files:
  - "*.html"
prefixes:
  page:
    - "*.html"
```

- **THEN** before using its defaults, Ardent SHALL verify the manifest metadata against `describe` on the supported
  `ardent:format/scanner@0.1.0` export
- **AND** Ardent MAY reuse a successful check for the same manifest bytes, component bytes and supported interface

#### Scenario: Changed manifest excludes all previously tracked files

- **WHEN** only the Rust manifest changes from `*.rs` to `*.txt`, the component still declares `*.rs`, and the project
  contains no text files
- **THEN** the sync SHALL report the mismatch, exit with status 1 and skip stale-structure deletion
- **AND** the existing Rust structures and stamps SHALL stay unchanged

#### Scenario: View manifest

- **WHEN** `.ardent/plugins/comments/plugin.yaml` contains:

```yaml
schema: 1
name: comments
version: 0.1.0
kind: view
component: comments.wasm
```

- **THEN** Ardent loads the view plugin from `.ardent/plugins/comments/comments.wasm`

#### Scenario: Name does not match the directory

- **WHEN** `.ardent/plugins/html/plugin.yaml` contains `name: xml`
- **THEN** every Ardent command fails with a message that names the manifest and both names

### Requirement: Lock

During a sync and the writes after it, Ardent SHALL hold an exclusive operating-system lock on `.ardent/cache/lock`. A
second Ardent process SHALL wait for the lock. The lock SHALL end when the process that holds it ends.

#### Scenario: TUI and CLI at the same time

- **WHEN** the TUI is in a sync and an agent runs an Ardent command
- **THEN** the command starts its own sync only after the TUI's sync has written its results

#### Scenario: Crash during a sync

- **WHEN** an Ardent process ends during a sync without releasing the lock
- **THEN** the next Ardent command gets the lock without waiting and without manual cleanup

### Requirement: Atomic writes

Ardent SHALL write each file in `.ardent/` into `.ardent/cache/tmp/` first and then rename it into place.

#### Scenario: Crash during a write

- **WHEN** an Ardent process ends while it writes a view file
- **THEN** the view file has either its old content or its new content
- **AND** any partly written file is under `.ardent/cache/tmp/`

### Requirement: Update installed release format plugins

From any project directory, `ardent update` SHALL compare installed format packages with the running release by path and
content and replace each differing bundle in full. Matching directory and manifest names identify a bundle even after
local edits. The command SHALL preserve project configuration and unrelated plugins. It SHALL install an absent format
only if a bundle being updated requires it and neither scope supplies it.

#### Scenario: A component changes without a version change

- **WHEN** the bundled Markdown component differs from the installed component and both manifests give the same version
- **AND** the reader runs `ardent update` from a project subdirectory
- **THEN** the command names Markdown as updated and the installed package matches the complete bundled package

#### Scenario: The release changes only a supporting file

- **WHEN** the release changes a nested documentation file and removes another file from its Rust package
- **THEN** running `ardent update` installs the new file contents and removes the obsolete file

#### Scenario: Project installation choices survive an update

- **WHEN** Markdown is installed but disabled, Rust is absent, and a third-party plugin is installed
- **THEN** the command updates Markdown if it differs, leaves Rust absent and preserves every third-party file
- **AND** the project configuration, including comments and overrides, stays byte-for-byte identical

#### Scenario: A reader keeps a local fork under the bundled name

- **WHEN** the project contains a locally built `markdown` format plugin with an extra file and a separate `my-markdown`
  plugin
- **AND** the reader runs `ardent update`
- **THEN** the command replaces the complete `markdown` package without prompting, including removing the extra file
- **AND** every file in `my-markdown` retains its contents

#### Scenario: All installed release packages match

- **WHEN** a reader runs `ardent update` again after a successful update
- **THEN** it reports that the installed release plugins are current, exits successfully and changes no files

### Requirement: Keep the previous package usable on update failure

If Ardent cannot read, validate or install a replacement, it SHALL report the affected plugin, return failure and leave
that plugin's previous package usable. A concurrent Ardent sync SHALL see a complete package.

#### Scenario: The bundled component cannot be loaded

- **WHEN** the installed Rust plugin works and the bundled replacement contains an invalid component
- **THEN** `ardent update` fails, names Rust, and the next sync can still use the original Rust package

#### Scenario: Publishing the staged replacement fails

- **WHEN** the candidate package is complete but Ardent cannot put it in the installed location
- **THEN** the command identifies the plugin and its original files remain at the installed location

#### Scenario: Update stops between directory renames

- **WHEN** a filesystem requires two renames and the updater stops after moving the original package to
  `.ardent/plugins/.ardent-update-<name>/`
- **THEN** the next sync, browse or update restores the original before inspecting installed plugins, even if the cache
  has been cleared
- **AND** if the replacement already reached its installed path, Ardent keeps it and completes cleanup

#### Scenario: Only some plugins can be updated

- **WHEN** one replacement fails and another can be installed
- **THEN** the command reports both the successful replacement and the failed plugin and exits with failure

#### Scenario: An interrupted update has conflicting files at the installed path

- **WHEN** the previous package is in the backup and the installed directory contains a different nonempty tree from the
  staged replacement
- **THEN** Ardent preserves both trees, names the backup and continues syncing files handled by healthy formats
- **AND** if the installed directory is empty, Ardent restores the previous package and leaves unrelated backup
  directory entries in place

#### Scenario: A shared Unix package is updated with a restrictive umask

- **WHEN** a reader updates an installed plugin that other project members can read
- **THEN** existing paths retain their sharing permissions and new files and directories inherit the containing
  directory's access policy
- **AND** if the updater cannot preserve an existing owner, it reports failure and leaves the original package installed
- **AND** when update creates `cache/`, `cache/tmp/` or `cache/lock`, each inherits project access

#### Scenario: Another Windows reader recovers a published package

- **WHEN** the updater stops after publishing a replacement and before removing the backup
- **THEN** existing package paths already have their original access rules and new paths inherit their directory's rules
- **AND** a reader with project access can verify the replacement and finish recovery

#### Scenario: A backup contains an unrelated manifest file

- **WHEN** a marked update backup contains an unrelated `plugin.yaml`
- **THEN** sync, browse and update preserve that file and recover the package

### Requirement: XDG homes

Ardent SHALL use absolute `XDG_CONFIG_HOME` and `XDG_CACHE_HOME` paths. When either variable is absent, empty or
relative, Ardent SHALL use the corresponding home-directory default, `.config` or `.cache`. Reading user settings SHALL
leave the configuration directory untouched.

#### Scenario: Default configuration home

- **WHEN** the XDG configuration home is unset and the user's home contains `.config/ardent/config.yaml`
- **THEN** sync reads settings from that file

### Requirement: User configuration

Ardent SHALL read optional schema-1 settings from `$XDG_CONFIG_HOME/ardent/config.yaml`. For an enabled format, project
settings SHALL override individual user keys, including named prefixes. A project list SHALL replace the corresponding
user list, including when the project supplies an empty list. Ardent SHALL resolve inherited patterns relative to the
project root. Absent user settings SHALL allow existing projects to sync as before.

#### Scenario: Project enables only Markdown

- **WHEN** user settings configure Rust and the project enables only Markdown
- **THEN** sync applies Markdown settings and skips Rust source files

#### Scenario: Override files and retain excludes

- **WHEN** user settings define Markdown files and exclude `vendor/`, the project overrides only Markdown files with
  `["docs/**/*.md"]`, and both `docs/intro.md` and `README.md` exist
- **THEN** sync tracks `docs/intro.md`, skips `README.md` and continues excluding `vendor/`

#### Scenario: Explicitly clear the user exclude list

- **WHEN** the user excludes `docs/` and the project sets `exclude: []`
- **THEN** a matching source under `docs/` can appear in the outline browser

#### Scenario: No user settings

- **WHEN** the user config file is absent and the project supplies settings and packages
- **THEN** sync uses the project settings and packages and leaves the user config file absent

### Requirement: Compilation cache scope

Ardent SHALL accept `compilation_cache: user` or `compilation_cache: project` independently of the selected portable
package's location. The default SHALL be `user`. Both scopes SHALL store compiled code under the user's cache home. The
project scope SHALL isolate compiled code by project root. The scope SHALL affect only reuse of compiled code.

#### Scenario: Independent installation and compilation cache scopes

- **WHEN** a reader scans the same source with the same component installed in either scope, using each cache scope
- **THEN** all four combinations produce the same outline and component digest

#### Scenario: Find or clear compiled code

- **WHEN** a reader runs a scan that needs to compile a component
- **THEN** the shared cache uses `$XDG_CACHE_HOME/ardent/compiled/shared/` and the project cache uses
  `$XDG_CACHE_HOME/ardent/compiled/projects/<project-id>/`, according to the selected scope
- **AND** Ardent derives the project ID from the canonical project root

#### Scenario: Cache unavailable or inside the checkout

- **WHEN** the selected cache is unavailable or resides inside the project
- **THEN** sync can scan the portable component in memory

#### Scenario: Separate project caches

- **WHEN** two projects select project scope and both compile the same user package
- **THEN** each project populates its own compilation cache, and clearing one preserves the other's compiled code

### Requirement: Select a named theme

The optional `theme` key in project and user `config.yaml` SHALL select a filename stem. The project selector SHALL win
over the user selector. With neither selector the browser SHALL use the built-in palette. Ardent SHALL reject empty
names, `.` and `..`, path separators and absolute paths before looking up a theme.

#### Scenario: Project selects a different theme

- **WHEN** user settings select `daylight` and project settings select `catppuccin`
- **THEN** the browser loads `catppuccin.yaml` from the user's Ardent theme directory

### Requirement: Resolve colors within the selected theme

Ardent SHALL look up the selected name only in `$XDG_CONFIG_HOME/ardent/themes/<name>.yaml`, using the existing XDG
configuration home rules. The theme mapping SHALL contain `schema: 1` in any key order. Each omitted source category or
outline kind SHALL use its built-in color. Reading a theme SHALL leave the directory and file untouched. The browser
SHALL reject theme files larger than 1 MiB and report the limit and file path.

#### Scenario: A checkout contains a theme of the same name

- **WHEN** both the user theme directory and a project's `.ardent/themes/` contain `catppuccin.yaml`, and the selected
  name is `catppuccin`
- **THEN** the browser uses only the installed user file
- **AND** an outline kind omitted from that file uses its built-in color even if the project copy supplies it

#### Scenario: Restore the palette

- **WHEN** the reader removes the last effective `theme` selector while browsing
- **THEN** source highlights and outline labels use their built-in colors and the saved theme files remain available

### Requirement: Source and outline entries

The optional `source` map SHALL accept `keyword`, `string_literal`, `comment`, `heading` and `code`. The optional
`outline` map SHALL accept exact node kind names, including plugin-defined kinds and the built-in `file` kind. Values
SHALL be strings of the form `#RRGGBB`, accepting upper- or lowercase hexadecimal digits.

#### Scenario: Configure a function and a comment

- **WHEN** a reader sets `outline.fn` to `"#88CCFF"` and `source.comment` to `"#B0B0B0"` and opens a Rust file
- **THEN** function labels and highlighted comments use their respective colors

### Requirement: Report a theme lookup or parse error

The browser SHALL name the file and cause when an active theme file is unreadable or invalid. If the selected theme is
missing from the user theme directory, the diagnostic SHALL identify the expected path.

#### Scenario: A project selects a theme the reader has not installed

- **WHEN** the selected theme exists only in the checkout
- **THEN** the browser reports the missing file in the user theme directory

#### Scenario: Mistyped color

- **WHEN** a reader sets `source.comment` to `"#GG1020"` in the user theme and opens the browser
- **THEN** Ardent names the theme file and reports the invalid comment setting
- **AND** the reader can still run `ardent sync`

### Requirement: Select enabled plugins

Interactive init SHALL show **Enabled plugins** with one row per distinct installed plugin across both scopes plus any
enabled plugin missing from both scopes. Fresh rows SHALL start unchecked. On a repeat visit explicit selections and
their dependencies SHALL start checked. Missing explicit selections SHALL be checked, disabled and labeled missing. Init
SHALL preserve them when saving other choices.

#### Scenario: Inventory and project precedence

- **WHEN** init reopens a project with no enabled plugins, both scopes contain Markdown, the user has a third-party
  plugin and Rust exists only beside the executable
- **THEN** the picker shows one Markdown row and one third-party row, both unchecked, and omits Rust.
- **AND** selecting Markdown uses the project copy on sync.

#### Scenario: Reopen after removal

- **WHEN** the user removes the last installed copy of enabled Rust and opens init again
- **THEN** Rust appears checked and marked missing, cannot be toggled, and remains configured after confirmation.
- **AND** reinstalling Rust makes its checked row selectable on the next visit.

#### Scenario: Cancel init

- **WHEN** the user cancels init in the picker
- **THEN** the terminal is restored and no project or package changes.

#### Scenario: Run without a terminal

- **WHEN** init runs without an interactive terminal in a new or existing project directory
- **THEN** it exits unsuccessfully, explains that an interactive terminal is required and writes nothing.

### Requirement: Install the release and user packages

On macOS and Linux, `just install` and the README's `curl ... | sh` command SHALL install Ardent and its matching
Markdown, Rust, YAML, markdown-task and datetime packages without Python. The latter SHALL work outside a source
checkout. Installation SHALL create the XDG user plugin directory and refresh the complete built-in packages there when
their paths or contents differ. It SHALL preserve other plugins and project installations.

#### Scenario: Reinstall with a changed component at the same version

- **WHEN** the user's older Markdown package reports the release version and the user reinstalls Ardent
- **THEN** the user copy matches the release, including the component bytes, and other named plugins retain their
  contents.
- **AND** after fresh init with Markdown selected and no project pin, Tab on a checked Markdown item shows
  `checked: true`.

#### Scenario: Install outside the checkout

- **WHEN** someone runs the documented shell pipeline from an empty directory with the documented prerequisites
- **THEN** the installed executable runs and all five complete built-ins exist under the user's XDG Ardent plugin
  directory.

### Requirement: Manage installed packages by scope

`ardent plugin ls` SHALL list the name, version and scope of each installed copy. `ardent plugin install <name>` SHALL
install or refresh a named release package. `ardent plugin remove <name>` SHALL remove only the named installed copy.
Both commands SHALL default to user scope and accept `--project` for project scope. Neither command SHALL edit project
enablement.

#### Scenario: List both copies

- **WHEN** the user runs the list command inside a project with Markdown installed at both scopes
- **THEN** the output identifies both versions and their respective scopes, including when the versions match.

#### Scenario: Refresh one copy and remove the other

- **WHEN** someone runs `ardent plugin install markdown --project` and then `ardent plugin remove markdown`
- **THEN** the project copy matches the release, the user copy is absent and the project configuration retains its
  contents.

#### Scenario: Remove a project pin

- **WHEN** someone runs `ardent plugin remove rust --project` with Rust installed in both scopes
- **THEN** the user copy remains and the next sync of a project that enables Rust uses it.

### Requirement: Interactive package management

`ardent plugin` SHALL ask for user or project scope before opening its checklist. It SHALL check packages installed in
that scope and leave available release packages missing there unchecked. Unchecking an installed package SHALL visibly
mark it **Remove** before confirmation. Confirming SHALL install or refresh checked release packages and remove
unchecked installed packages in that scope.

#### Scenario: Review removal before confirmation

- **WHEN** the user chooses user scope, unchecks installed Rust and checks missing Markdown
- **THEN** the picker marks the user Rust copy **Remove** before any package changes.
- **AND** confirming installs user Markdown and removes user Rust while preserving project copies and enablement.

#### Scenario: Cancel package changes

- **WHEN** the user cancels after marking a package for removal
- **THEN** all installed packages retain their contents.

### Requirement: Update an installed bundled view plugin

When the installed project package has the name and view kind of a bundled view plugin, `ardent update` SHALL replace a
differing package with the complete release copy. It SHALL preserve the stored view files and the project’s enablement
settings.

#### Scenario: A project updates markdown-task

- **WHEN** the project has a modified `markdown-task` view package and a stored deadline and the reader runs
  `ardent update`
- **THEN** the installed package matches the release and the view file and project configuration retain their original
  bytes

### Requirement: Declare writable stored fields in a view manifest

A stored view plugin MAY declare writable fields in an optional `writable_fields` mapping in `plugin.yaml`. Each key
SHALL name a stored field and its value SHALL identify the field’s edit type. Ardent SHALL support `date` for a calendar
date stored as text. Omitting the mapping SHALL preserve compatibility with existing view packages and leave their
contributions read-only.

#### Scenario: The Markdown task package declares its deadline

- **WHEN** an enabled Markdown task package declares `writable_fields: {deadline: date}` and associates an existing
  inline row with that field
- **THEN** the reader can edit that row as a date

#### Scenario: Install a package with the existing manifest format

- **WHEN** a view plugin supplies inline rows and its manifest omits `writable_fields`
- **THEN** the reader can display its rows and they remain read-only

#### Scenario: Unsupported edit type

- **WHEN** a view manifest declares an unrecognized edit type
- **THEN** Ardent reports the invalid declaration and preserves the plugin’s stored view files

### Requirement: Configure personal browser navigation

Ardent SHALL read optional `browser.keymap` and `browser.property_editor` settings from the existing schema-1 user
configuration. The editor setting SHALL accept `standard` (default) or `vim`. A keymap SHALL override navigation
bindings by context and action. Omitted actions SHALL retain their defaults. The reader guide SHALL list the defaults
and give a working remap.

#### Scenario: Change one shortcut

- **WHEN** a user adds the following settings to their user configuration and opens the browser

  ```yaml
  schema: 1
  browser:
    property_editor: vim
    keymap:
      focus:
        explorer: Ctrl+Left
  ```

- **THEN** Ctrl+Left replaces Ctrl+h for moving from either right pane to Explorer and the other focus shortcuts keep
  their defaults
- **AND** editing a writable value opens in Vim Normal mode

#### Scenario: Reuse a key across panes

- **WHEN** the reader assigns the same key to different movement actions in Outline and Source
- **THEN** pressing it performs only the action for the focused pane

### Requirement: Diagnose unusable browser bindings

The browser SHALL reject an unknown action, key or editing preset with a diagnostic identifying the setting. If a key
would invoke two actions in the same input context, the diagnostic SHALL identify the key and both actions. The reader
SHALL retain usable controls with the built-in defaults when the browser first loads invalid keymap settings.

#### Scenario: Assign a focus key to two actions

- **WHEN** both moving from Outline to Explorer and moving from Outline to Source use Ctrl+h
- **THEN** the browser names Ctrl+h and both conflicting actions and the default focus keys remain usable

### Requirement: Locate tag definitions and assignments

Project `config.yaml` SHALL accept an optional `tag-definitions` mapping. Ardent SHALL read per-node custom tag
assignments, node-owned declarations and their values from `.ardent/views/<source path>/@tags.yaml`, using the stored
view entry and anchor rules. These records SHALL belong to the project and survive a cache rebuild. Projects without
either addition SHALL continue to open.

#### Scenario: Rebuild the example cache

- **WHEN** a reader removes the example project's cache, syncs and opens the second checkbox in `notes.md`
- **THEN** its two additional tags and its stored priorities reappear from project config and
  `.ardent/views/notes.md/@tags.yaml`
- **AND** the existing deadline remains available from its own view entry

#### Scenario: Move a tagged node

- **WHEN** sync resolves an existing tag entry's anchor in another source file
- **THEN** the entry follows the node under the new source path with its tags, declarations and values intact
- **AND** an unresolved anchor stays in its last known file and contributes to no other node

#### Scenario: An orphan retains a local declaration for recovery

- **WHEN** a node with a locally declared `review-note` and a saved value disappears and sync leaves its anchor orphaned
- **THEN** the view entry retains its ID, declaration and value and supplies no property to a sibling
- **AND** when the anchor is confirmed on the recovered node, the same declaration and value appear there

#### Scenario: Rename a node with an empty property

- **WHEN** sync reattaches the anchored entry to a renamed function before the reader has set its local property's value
- **THEN** the renamed function still shows that empty declaration after a cache rebuild and reopen

### Requirement: Declare plugin tag namespaces and view mixins

A package MAY set `namespace` in `plugin.yaml`. It SHALL follow the plugin name rules and default to `name`. A view
package MAY declare mixins under `tags` by local name. Each property's local name SHALL identify a row the view emits. A
mixin MAY list qualified types in `applies-to`. While the plugin is enabled, Ardent SHALL add it as a prototype in each
target type’s `tags`. The host SHALL reject ambiguous row bindings within a package.

#### Scenario: Enable a namespaced view

- **WHEN** a project enables the view package `markdown-task`, whose manifest sets `namespace: markdown` and declares a
  local mixin `task` with the property `deadline`
- **AND** the mixin declares `applies-to: [markdown.checkbox]`
- **THEN** the `tags` of `markdown.checkbox` include the prototype `markdown.task`, and an emitted deadline row binds to
  `markdown.task.deadline`
- **AND** plugin selection, the stored view filename and the view key in formulas use `markdown-task`

#### Scenario: A field name belongs to two mixins in one view package

- **WHEN** a view manifest declares the row `deadline` under two different mixins
- **THEN** the host reports the ambiguous binding and preserves the existing view files

### Requirement: Retain an approved workspace edit across restarts

Before its first source write, Ardent SHALL save the approved workspace edit in `.ardent/.pending-workspace-edit.yaml`.
The record SHALL identify the original and expected source, each replacement and its location, and the inputs for
checking the grant and reference resolution. Private per-user verification data SHALL bind the record to the project and
the approval. Preview and cancellation SHALL preserve any existing record.

#### Scenario: Restart during an approved rename

- **WHEN** the declaration reaches disk and the process stops before writing a caller
- **THEN** the next project sync verifies the record and recognizes the completed declaration
- **AND** before writing the pending caller, it rechecks the approved source scope, grant and resolution inputs
- **AND** after all approved writes reach disk, sync clears the record and a repeated sync preserves the source

#### Scenario: A pending caller changes

- **WHEN** recovery finds that a caller matches neither its original nor its approved contents
- **THEN** it preserves the caller and the record, identifies the conflict and reports which replacements reached disk

#### Scenario: An interrupted write leaves the original bytes at the destination

- **WHEN** recovery finds the original bytes in a file whose publication started
- **THEN** it uses private progress and file identity to distinguish an unexchanged candidate from a restored file
- **AND** if it cannot establish which occurred, it preserves the files and reports the conflict

#### Scenario: A copied or altered record lacks the original approval

- **WHEN** sync cannot verify a recovery record for this project and approving user
- **THEN** it reports the verification failure and preserves the source files and the record

#### Scenario: The approving user abandons a conflicting edit

- **WHEN** the approving user runs `ardent action abandon-workspace-edit` in the project
- **THEN** Ardent consumes that approval under the project lock and removes its pending record, even if the project copy
  was lost
- **AND** completed writes, pending source files and intervening edits keep their current contents
- **AND** a later sync can refresh the outline and a restored copy of the old record cannot authorize writes

### Requirement: Resolve dependencies from installed packages

Init, the browser and sync SHALL follow each selected package's manifest dependencies transitively, once per package.
Each lookup SHALL prefer the project copy and use the user copy only when the project copy is absent. Ardent SHALL check
the required kind and report a missing, invalid or cyclic dependency with its chain and cause.

#### Scenario: An existing project gains a dependency

- **GIVEN** an existing project enables `markdown-task` and the installed update adds requirements on `markdown` and
  `datetime`, both available in user scope
- **WHEN** a reader runs `ardent sync` and opens the project without rerunning init
- **THEN** sync tracks Markdown files, the reader can edit a typed deadline and the configuration retains its bytes

#### Scenario: A broken project pin shadows a user package

- **WHEN** the project copy of `datetime` has the wrong kind and a valid user copy exists
- **THEN** sync reports `markdown-task -> datetime`, the project path and the kind mismatch and exits with status 1
- **AND** independent formats still sync and existing deadlines retain their stored text

#### Scenario: A transitive dependency closes a cycle

- **WHEN** a selection requires `a -> b -> c -> b`
- **THEN** init identifies that cycle and lets the user revise the selection before saving
- **AND** a project opened with this selection reports the cycle and keeps unrelated plugins available

### Requirement: Show why a dependency is enabled

Init SHALL show installed dependencies checked with the names of the packages that require them. It SHALL preserve
explicit selections separately, recompute requirements on each toggle and save only explicit choices. It SHALL reject a
new selection with unsatisfied dependencies before writing and preserve previously configured missing entries.

#### Scenario: Select only Markdown tasks

- **WHEN** a reader selects only `markdown-task`
- **THEN** `markdown` and `datetime` show as checked and required by `markdown-task`
- **AND** confirming saves only `markdown-task` under `views` and reopening init shows the same three checked rows

#### Scenario: Drop a requirement

- **WHEN** the reader clears `markdown-task` after explicitly selecting `datetime` and enabling another plugin that also
  requires `markdown`
- **THEN** both dependencies stay checked
- **AND** clearing the other plugin releases `markdown` while `datetime` stays checked

#### Scenario: Revise a selection after a missing dependency

- **WHEN** a reader tries to enable `markdown-task` without an installed `datetime`
- **THEN** init shows `markdown-task -> datetime` and suggests `ardent plugin install datetime`
- **AND** the reader can revise or cancel the selection with the original project and packages intact

### Requirement: Supply the bundled value plugin

The release SHALL include `datetime` in the same inventory as the other bundled plugins for installation, listing,
removal and updates. Updating a project copy of `markdown-task` SHALL ensure its bundled dependencies are available
before replacing that copy. The update SHALL preserve configuration, view entries and unrelated package choices.

#### Scenario: Update an older project installation

- **WHEN** `ardent update` upgrades a project copy of `markdown-task` and neither scope has `datetime`
- **THEN** it installs the bundled `datetime` in project scope before publishing the new view plugin
- **AND** a failed dependency install leaves the old view plugin usable and reports the cause

#### Scenario: Reuse the standard installation

- **WHEN** an update requires `datetime` and a valid user copy supplies it with no project pin
- **THEN** the project uses that package and gains no local copy

### Requirement: Retain the approved relocation through publication

Ardent SHALL serialize writes and durably bind the approved source, destination, original and intended file states, path
correspondence and affected authored data to the workspace approval before the first replacement. Recovery SHALL survive
loss of the derived cache. Ardent SHALL resolve a matching pending move before accepting further actions or syncing any
affected file. Conflicts SHALL preserve both the external changes and the pending record.

#### Scenario: Restart after publishing the destination

- **GIVEN** the destination has reached disk but removal and caller repairs are pending
- **WHEN** the approving user clears the cache and runs sync with matching inputs
- **THEN** Ardent recognizes the published destination, rechecks permission and resolution against the approved inputs
  and finishes only pending writes
- **AND** a second sync creates no duplicate declaration and repeats no source edit

#### Scenario: A caller changes during interruption

- **WHEN** recovery finds an external edit in a pending caller or an undo of a published replacement
- **THEN** Ardent names the conflicting path, reports completed and remaining writes and preserves the user's bytes
- **AND** `.ardent/.pending-workspace-edit.yaml` remains available for reconciliation and ordinary actions cannot
  proceed

#### Scenario: Lose the ability to verify a pending repair

- **WHEN** required server evidence is unavailable or a dependency loses its visibility grant during interruption
- **THEN** Ardent identifies the blocked check and retains the approval without applying further repairs
