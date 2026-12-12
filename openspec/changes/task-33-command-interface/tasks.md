# TASK-33 implementation

## 1. Declarations and discovery

- [x] 1.1 Add the command prototype and inherited membership in core. Test duplicate paths, qualified targets, the same
  name for an action and command, and missing providers. Update the declaration guide and AOM status.
- [x] 1.2 Separate Formula and Operation. Test pure reads, a void result and rejection of effects in formulas or
      multiple calls in one operation. Document the call syntax.
- [x] 1.3 Expose command discovery and invocation for one selection. Test argument errors, denied direct requests and
  commands that become unavailable after discovery.

## 2. Host actions and interaction

- [x] 2.1 Route creation and semantic rename through the shared interface. Test creation of a permitted Rust function,
  the existing rename prompt, exact approval and stale previews. Update the README examples.
- [x] 2.2 Display command and action references in the catalog and inspector. Test offline inspection and selection
  restoration without starting a command.
- [x] 2.3 Add async command bindings and host interaction. Document the plugin contract. Run a test guest that resumes
  after a prompt while the terminal handles resize and another caller can sync.
- [x] 2.4 Test cancellation, late responses, plugin failure and a revoked grant during review. Verify no unapproved
  candidate reaches disk.

## 3. Datetime commands

- [x] 3.1 Contribute both commands on the date property prototype and reuse the pure functions. Verify inheritance on
  project dates and Markdown deadlines, with no calendar logic in the host.
- [x] 3.2 Save through the property editor. Test reopening, leap days, overflow, stale edits and invalid, empty or
  read-only targets. Show both edits and a read-only formula in the README.

## 4. Integration checks

- [x] 4.1 Run guest and packaging checks, rebuild changed bundles and run `just check-fast` after the last fix.
- [x] 4.2 Format changed Markdown, read back TASK-33 and run `openspec validate --all --strict`.
- [ ] 4.3 After review, record the maintainer's or delegated final `just check` result in TASK-33.

## Workflow follow-up

- Sync and archive the change and close TASK-33 in the implementation PR after the gate passes.
