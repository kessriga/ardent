# Tasks

## 1. Resolve defaults in the core

- [ ] 1.1 Define intrinsic defaults in `ardent-core`. Test every catalog type against AOM.md, including the fields of
  `0..0`, configured Integers and all typed Lists.
- [ ] 1.2 Resolve explicit defaults before intrinsic ones. Test independent Integer properties, the visibility default,
  rejected zero, fixed choices and absence on required References and dates.
- [ ] 1.3 Test that optional lookup stays unset and existing values win. Verify creation preview still requests an
  outstanding priority and accepts an inherited named child value. Document this distinction in README.md.

## 2. Load plugin defaults

- [ ] 2.1 Add the optional defaults export to the value interface and document it in `guests/README.md`. Check the
  datetime guest declares absence and its parser still rejects empty text.
- [ ] 2.2 Validate provider defaults in `ardent-format` and register them through `ardent-cli`. Test a concrete value,
  explicit absence, a legacy provider and malformed exports. Verify other providers still work after an error.
- [ ] 2.3 Rebuild the affected guest packages and fixtures per the guest guide. Verify the bundled datetime package
  loads and preserves a saved date through reopen.

## 3. Store and edit property defaults

- [ ] 3.1 Confirm maintainer approval for the schema 1 `default` key before changing the format. Round-trip project,
  extension and node-local declarations, including explicit empty values. Test older declarations without the key.
- [ ] 3.2 Validate defaults on load and save. Test a conflicting range, choice, plugin date and target restriction.
  Verify rejected saves leave declarations and instance values intact.
- [ ] 3.3 Include Reference defaults in target tracking. Verify a move and recovery update the target and preserve fixed
      String markers.
- [ ] 3.4 Edit the explicit default in the Inspector and document the setting in README.md. Test setting, changing and
      removing it, including an explicit false. Verify other properties and existing values stay unchanged.

## 4. Clear optional values

- [ ] 4.1 Route inline and viewer `x` through the owning writer. Test inherited priorities, visibility, lists, color,
  named child settings and stored deadlines. Update the README keyboard instructions.
- [ ] 4.2 Recheck clears under the project lock. Test stale selections, required and read-only properties and source
  properties with and without a verified removal. Check unrelated data and source bytes.
- [ ] 4.3 Compare missing, cleared and explicitly saved `false`, `0`, `""` and `[]` after sync, cache rebuild and
      reopen. Verify that saving a new value removes its local absence marker.

## 5. Verify the complete change

- [ ] 5.1 Run `just check-fast` after each code or input change, including the final review fix. Resolve failures.
- [ ] 5.2 Format changed documentation with `just fmt-md`, read TASK-62 through Backlog and run
  `openspec validate --all --strict`. Review the complete diff.
- [ ] 5.3 At finalization, record the maintainer's passing `just check` after the last fix, or run it if delegated.

## Workflow follow-up

- Archive the change in the implementation PR, verify the resulting specs and update the TASK-62 reference and summary.
