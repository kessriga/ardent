# Tasks

## 1. Resolve requirements by tag

- [ ] 1.1 Confirm maintainer approval of the proposed configuration and view representation before changing the format.
      Record the reviewed example in the change.
- [ ] 1.2 Declare `⁘system.tag.requires` with fixed `union(this)` in `ardent-core`. Test local edits, shared ancestors,
      distinct contributors, duplicate short names, unavailable references and attempts to override the formula.
- [ ] 1.3 Import built-in and plugin requirements on their owners. Test Rust field creation with a project extension and
      unchanged argument, application and composite field rules.
- [ ] 1.4 Read old declarations and write local lists on save. Test round trips for project, extension and node-local
      declarations, renames and rejected conflicts. Add a verified migration example to the README.
- [ ] 1.5 Replace global property flag checks with receiver-specific validation. Test the one-off and recurring tags as
      fixtures, including zero, false, empty containers and a restore that would expose absence.

## 2. Validate formula inputs

- [ ] 2.1 Bind compiled property reads and template references to qualified keys in their receiver contexts. Test stored
      inputs, conditional reads, dynamic keys and child reads alongside the existing CEL input tests.
- [ ] 2.2 Check transitive requirements at load and on declaration edits. Test adding a requirement, weakening an
      ancestor, editing an inherited formula and removing the last required input. Verify the diagnostic path and
      unchanged data.
- [ ] 2.3 Test local inputs, cycles, constant absence and runtime failure. Verify optional formulas and unrelated edits
      still work. Add the start and due date example to `AOM.md` and check it against the fixtures.

## 3. Complete drafts and show requirements

- [ ] 3.1 Separate suggestions from supplied inputs in node and project tag drafts. Test identical outstanding fields
      across terminal, CLI and agent previews, including child owners, derived values and stale approval.
- [ ] 3.2 Route tag assignments through the same checks. Test valid prefill, absent dates, explicit clears, inherited
      values, cancellation and reopening after confirmation.
- [ ] 3.3 Replace the property flag editor with local requirement editing. Test the read-only formula, contributor names
      and `*` in both displays through removal of the final contributor. Verify README instructions in the terminal.

## 4. Initialize existing nodes

- [ ] 4.1 Persist shared typed values and individual links. Test invalid links, exclusive ownership, local edits,
      restore, rename, orphan handling, moves and reference repair through sync and a cache rebuild.
- [ ] 4.2 Compare affected receivers across tracked sources, including nodes without entries. Test 100 missing values
      across files, one stored payload, a default change from 5 to 7, a later provider value of 9 and independent
      overrides.
- [ ] 4.3 Collect one replacement per property when necessary. Test incompatible constraints, unavailable writers,
      absent defaults, cancellation and preservation of valid values. Document the bulk edit and check the example after
      reopening.
- [ ] 4.4 Publish through the declaration edit journal. Test stale membership, concurrent edits, interrupted writes,
      repeated recovery and preservation of unrelated source and view data.

## 5. Verify the integrated change

- [ ] 5.1 Run `just check-fast` during implementation and after the last review fix. Follow the guest guide if guest
      inputs change. Record the result in TASK-61.
- [ ] 5.2 Format changed documentation with `just fmt-md` excluding snapshot inputs. Review the diff, read TASK-61
      through Backlog and pass `openspec validate --all --strict`.
- [ ] 5.3 At finalization record the maintainer's passing `just check` after the last fix, or run it if delegated. Leave
      the verification item open until that result exists.

## Workflow follow-up

- Archive the change in the implementation PR, verify the synced specs with strict validation and finish the Backlog
  record.
