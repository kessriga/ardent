# Bundled view package

## MODIFIED Requirements

### Requirement: Install the release and user packages

On macOS and Linux, `just install` and the README's `curl ... | sh` command SHALL install Ardent and its matching
Markdown, Rust and markdown-task packages without Python. The latter SHALL work outside a source checkout. Installation
SHALL create the XDG user plugin directory and refresh the complete built-in packages there when their paths or contents
differ. It SHALL preserve other plugins and project installations.

#### Scenario: Reinstall with a changed component at the same version

- **WHEN** the user's older Markdown package reports the release version and the user reinstalls Ardent
- **THEN** the user copy matches the release, including the component bytes, and other named plugins retain their
  contents.
- **AND** after fresh init with Markdown selected and no project pin, Tab on a checked Markdown item shows
  `checked: true`.

#### Scenario: Install outside the checkout

- **WHEN** someone runs the documented shell pipeline from an empty directory with the documented prerequisites
- **THEN** the installed executable runs and all three complete built-ins exist under the user's XDG Ardent plugin
  directory.

## ADDED Requirements

### Requirement: Update an installed bundled view plugin

When the installed project package has the name and view kind of a bundled view plugin, `ardent update` SHALL replace a
differing package with the complete release copy. It SHALL preserve the stored view files and the project’s enablement
settings.

#### Scenario: A project updates markdown-task

- **WHEN** the project has a modified `markdown-task` view package and a stored deadline and the reader runs
  `ardent update`
- **THEN** the installed package matches the release and the view file and project configuration retain their original
  bytes
