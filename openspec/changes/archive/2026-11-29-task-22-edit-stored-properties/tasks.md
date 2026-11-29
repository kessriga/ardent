# Tasks

## 1. Declare and validate writable fields

- [x] 1.1 Add the manifest and component edit contracts. Test legacy packages and invalid declarations or bindings.
- [x] 1.2 Package the deadline binding and validator. Test leap days, invalid input and repair of old text.

Document the optional interface in `guests/README.md`. Exercise a computed row with the same label as a writable field.
Rebuild affected packages and fixtures following the guest guide. Check the packaged manifest and component together.

## 2. Load and persist a specific view entry

- [x] 2.1 Bind each writable row to its entry and field. Test duplicate labels, read-only rows and missing deadlines.
- [x] 2.2 Save under the project lock. Test reopen, conflicts and preservation of source and unrelated view data.

Carry the original field value to the editor. Re-read the entry and recheck eligibility before committing a replacement.
Exercise a removed target, an unrelated external edit, and byte-for-byte preservation on rejection.

## 3. Edit in the outline

- [x] 3.1 Add the property cursor, styles and key hints. Test mixed rows, empty nodes and return to outline mode.
- [x] 3.2 Connect the text editor to save. Test correction after rejection, Esc, refresh and immediate display.
- [x] 3.3 Update the reader guide. Follow its editing steps in a copy of the example project and reopen the file.

Exercise properties already open with Tab and rows opened by the first `e`. Test caret motion, insertion, deletion and
literal command keys in the draft. Check both Esc transitions.

## 4. Verify the integrated change

- [x] 4.1 Run the project’s fast code checks, Markdown formatter and strict OpenSpec validation. Record the results.

Use `just check-fast` after each code or build-input fix, including the final fix. Format changed Markdown with
`just fmt-md`, run `openspec validate --all --strict`, and read the edited task through the Backlog CLI.

## Workflow follow-up

- The maintainer runs `just check` on the final changes. Keep the Backlog verification item open until the maintainer
  confirms the result.
- Archive the OpenSpec change in the implementation PR and update the Backlog task with the confirmed outcome.
