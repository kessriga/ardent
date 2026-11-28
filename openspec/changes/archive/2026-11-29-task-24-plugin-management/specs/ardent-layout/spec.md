# Ardent layout delta

## MODIFIED Requirements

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

### Requirement: Initial content

After the user confirms, fresh init SHALL create a schema-1 project configuration with the chosen plugins under
`formats` or `views` according to kind, default settings for new entries, and empty excludes. It SHALL write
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

## ADDED Requirements

### Requirement: Select enabled plugins

Interactive init SHALL show **Enabled plugins** with one row per distinct installed plugin across both scopes plus any
enabled plugin missing from both scopes. Fresh rows SHALL start unchecked. On a repeat visit enabled rows SHALL start
checked. Missing enabled rows SHALL be checked, disabled and labeled missing. Init SHALL preserve them when saving other
choices.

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
Markdown and Rust packages without Python. The latter SHALL work outside a source checkout. Installation SHALL create
the XDG user plugin directory and refresh the complete built-in packages there when their paths or contents differ. It
SHALL preserve other plugins and project installations.

#### Scenario: Reinstall with a changed component at the same version

- **WHEN** the user's older Markdown package reports the release version and the user reinstalls Ardent
- **THEN** the user copy matches the release, including the component bytes, and other named plugins retain their
  contents.
- **AND** after fresh init with Markdown selected and no project pin, Tab on a checked Markdown item shows
  `checked: true`.

#### Scenario: Install outside the checkout

- **WHEN** someone runs the documented shell pipeline from an empty directory with the documented prerequisites
- **THEN** the installed executable runs and both complete built-ins exist under the user's XDG Ardent plugin directory.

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

## REMOVED Requirements

### Requirement: Select release format plugins during init

**Reason**: Init selects which installed plugins a project enables. Package installation has its own command.

**Migration**: Use `ardent plugin` to manage packages interactively and `ardent init` to select enabled plugins.

### Requirement: Explicit project scope for scripted init

**Reason**: Init requires an interactive terminal and retires its `--plugins` and `--project` flags.

**Migration**: Use `ardent plugin install <name> --project` inside an existing project to install a project copy. For
CI, supply the project configuration with the checkout.
