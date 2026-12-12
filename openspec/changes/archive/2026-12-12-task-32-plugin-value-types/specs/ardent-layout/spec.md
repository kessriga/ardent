# Plugin installation and selection

## MODIFIED Requirements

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

## ADDED Requirements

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
