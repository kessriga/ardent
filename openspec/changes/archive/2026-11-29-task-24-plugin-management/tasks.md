# Tasks

## 1. Package inventory and commands

- [x] 1.1 Add scoped inventory and `ardent plugin ls`. Test user-only listing outside a project and listing both copies
      of a same-name plugin inside one, including name, version and scope.
- [x] 1.2 Add named install, refresh and removal using verified, staged packages. Test both scopes, project pin
      fallback, same-version content changes, failure recovery, concurrent readers, and preservation of configuration
      and unrelated packages.
- [x] 1.3 Add the scope-first package checklist. Exercise prechecked installed entries, unchecked release candidates, a
      visible **Remove** action, cancellation, and confirmation in terminal tests. Document both scopes and verify the
      README commands against isolated installations.

## 2. Project enablement

- [x] 2.1 Replace init's installation flow with **Enabled plugins**. Test a fresh unchecked list, explicit empty
      confirmation, distinct names across scopes, third-party packages and omission of uninstalled built-ins.
- [x] 2.2 Support repeat init at the project root. Test retained format and view settings, a checked disabled missing
      entry that survives saving, a concurrent edit, and disabling a plugin without touching its files.
- [x] 2.3 Retire installation flags and migrate fixtures that use scripted init. Verify help, cancellation, nonterminal
      failure with no writes, nested project refusal and existing sync and browse tests. Update the README walkthrough
      and CI guidance.

## 3. Release installation

- [x] 3.1 Replace the Python install recipe with the shell entry point. Test the Cargo-configured and explicit install
      roots, a path containing spaces and the XDG default and override. Verify complete release and user packages,
      same-version refresh and preservation of third-party packages.
- [x] 3.2 Add the remote source-snapshot path and document prerequisites and the exact shell pipeline. Exercise the
      pipeline from an empty directory on macOS and Linux without Python on the install path.

## 4. Integration and verification

- [x] 4.1 Reproduce the reported upgrade with an old user Markdown component at the same version. Reinstall, select
      Markdown in a fresh init, open a checked item and verify Tab displays `checked: true`.
- [x] 4.2 Run `just check`, format changed documentation with `just fmt-md` and run `openspec validate --all --strict`.
      Read back the updated TASK-24 criteria, reference and status through Backlog.

## Workflow follow-up

- Archive this change and close TASK-24 in the implementation PR after verification.
