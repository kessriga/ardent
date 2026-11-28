# Design

## Context

Decision-4 puts project configuration in `.ardent/config.yaml`. Decision-8 distributes format plugins as separate
packages. The layout spec already gives a project copy precedence over a user copy. The running executable also has a
release directory from which `ardent update` restores project packages.

## Goals / Non-Goals

Keep two choices independent. The installation scope determines where the files live. The project configuration
determines which plugins run. Use the existing `formats` and `views` mappings and the existing package format.

## Decisions

### Build from one source revision

Use a POSIX shell entry point for the local recipe and remote installation. For the remote path, fetch a source snapshot
for one revision into a temporary directory, then build with Cargo and take the release packages from that same tree.
Document the Rust toolchain and download prerequisites. This approach works with the repository's checked-in components
and existing Cargo installation options, including the install-root override. Prebuilt executables would require a
separate release pipeline.

Keep complete release packages beside the installed executable for later installs and project updates. Once these are in
place, invoke the new executable's user-scope install command for each built-in. The normal CLI then owns XDG path
resolution, package verification and refresh for both installer entry points.

### Build each checklist from the data its command edits

Keep command dispatch, inventory and terminal interaction in `ardent-cli`. Reuse its existing terminal selection code.
For init, merge installed manifests from the user and project scopes by name, then include enabled names from both
project mappings. Read each installed plugin's kind to decide which mapping to edit. Release files beside the executable
supply candidates for installation only.

For package management, read the chosen installation directory and release package list. Show an installed third-party
package as checked. Keeping it checked preserves its files. Removing it requires explicitly unchecking it and confirming
the visible **Remove** action. Scope selection precedes this review.

### Change only the selected configuration entries

At a new root, build the schema-1 configuration after confirmation. At an existing root, read and validate the current
file, retain settings for checked and missing enabled entries, add defaults for newly enabled names and remove
explicitly disabled entries. Avoid writing on cancellation or an unchanged selection. Preserve the existing refusal to
create nested projects. Detect a concurrent configuration edit before replacing the file so a stale picker cannot
overwrite newer settings.

### Share package operations across entry points

Put scoped package commands in `ardent-cli`. Reuse release discovery, full-package comparison, verification and staged
publication from the release and update modules. Project operations use the existing project coordination. A user
installation can serve several projects, so coordinate replacement at the user installation and publish complete
packages there. Validate plugin identities before using names as directory paths. Keep package discovery and
verification in `ardent-format` and filesystem primitives in `ardent-core`.

## Risks / Trade-offs

- A project pin can still select an older package after reinstall. Keep the existing project update notice and
  `ardent update`.
- A removal at user scope can affect several projects. Show the scope and the pending removal before confirmation. A
  project retains a missing enabled entry so reinstalling can restore it.
- A failed refresh can strand an active installation. Stage and verify the replacement before publication, preserve the
  last working copy on failure, and exercise concurrent readers.
- A source build costs time on a fresh machine. The README must state the prerequisites before the remote install
  command.

## Migration Plan

Existing schema-1 projects need no conversion. Replace instructions that install packages during init with scoped plugin
commands. Automated jobs can use a checked-in project configuration and the noninteractive package commands. Update test
setup that currently depends on scripted init. Adapt Backlog criteria 5, 10 and 11 to the confirmed picker behavior when
the task record is next updated.
