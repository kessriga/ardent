# TASK-43 implementation tasks

## 1. Describe and inspect ordered arguments

- [x] 1.1 Add `#argument` and shared optional `allowed-values` to property and argument metadata. Test ordinary typed
      values, omitted versus empty rules, tag and qualified property declaration references, and inherited grants from
      two tags resolving to the same reference.
- [x] 1.2 Extend optional format metadata in `wit` and `ardent-format`. Exercise a richer parent-specific signature, a
      legacy creation signature, a scanner-only component and invalid argument metadata. Document both formats in
      `guests/README.md`.
- [x] 1.3 Replace the two action-specific lists in hosted discovery and the agent instructions. Test selector types,
      grant provenance, disabled and stale choices, same-named properties and multiple target paths. Verify
      selector-first CLI and plan submissions still resolve to the exact intended choice.
- [x] 1.4 Render the argument's allowed references and test inspecting an argument, a referenced tag and a referenced
      property. Verify return navigation, the function name description, and that choosing the same field tag opens two
      inputs on a braced struct and one on a tuple struct. Update the README inspection and creation walkthroughs.

## 2. Share candidate preparation and verification

- [x] 2.1 Extract the in-memory part of creation from source publication. Test a method with generated body children, a
      file-root insertion, a valid sibling renumbering, a second inserted sibling and an existing sibling absorbed by a
      heading. Compare old source bytes after each refusal.
- [x] 2.2 Support the marker and delimiter edits needed by the two formats. Exercise checked, unchecked and
      already-correct Markdown markers, existing Rust keyword handling and a rejected over-wide replacement. Verify the
      requested property again after rescan.

## 3. Ship Rust creation and property coverage

- [x] 3.1 Implement the Rust spec table for item containers, impls, traits and extern blocks. Give each supported child
      an ordered signature and descriptions. Compare grants and actual offers on each parent, including out-of-line
      modules and trait impls. For every offered pair, create an example and verify its direct parent after sync.
- [x] 3.2 Cover fields, variants, signature lists and annotations. Test named and tuple field signatures on structs and
      variants, required field types, duplicate names, separators, comments, CRLF, receivers and applicable insertion
      points for empty signature parts.
- [x] 3.3 Fill in the Rust property table using qualified declarations and writable ranges. Round-trip each property
      through discovery, execution and sync, including enum variant tuple fields, bounds, const generic types and
      existing contextual exclusions. Update the Rust examples and docs for each new signature family.

## 4. Ship Markdown creation and property coverage

- [x] 4.1 Implement the Markdown spec table and add fixtures for every offered pair, including nested headings, quotes
      and lists, file-start front matter and level-six headings. Verify new direct parentage, sibling preservation and
      exact surrounding bytes.
- [x] 4.2 Implement checkbox state editing and eligible heading title edits. Test nested and uppercase checkbox markers,
      a plain item containing a checked descendant, and ATX and setext headings. Verify direct heading-level edits and
      disabled property requests leave source untouched.
- [x] 4.3 Update the README with a create-checkbox then check-it example. Exercise it with the released guest packages
      and confirm the selected node path and checked value after sync.

## 5. Preview and execute reviewed plans

- [x] 5.1 Review create-result references using candidate bytes and ordinary discovery. Replace the function-specific
      list and update the agent instructions. Test a valid named-field follow-up, an unavailable tuple-field rename, and
      a later step that depends on an earlier previewed edit.
- [x] 5.2 Exercise preview cancellation, stale revisions, changed permissions and failure after a committed first step.
      Compare source, structure and authored files before and after review. Update the hosted-agent README example to
      explain when source changes.
- [x] 5.3 Compare the picker and hosted agent on the same Rust and Markdown fixtures. Verify qualified choices, order,
      constraints and disabled states, then create a field and a checkbox and set their properties through each entry
      point.

## 6. Verify the complete change

- [x] 6.1 Follow `guests/README.md` for native guest tests, package rebuilds and packaging tests. Verify the release
      packages and their metadata with the host integration tests.
- [x] 6.2 Run `just check-fast` after code or build-input changes during implementation and review. Format changed
      Markdown with `just fmt-md`, excluding Markdown snapshot inputs. Read the edited Backlog task through the CLI and
      run `openspec validate --all --strict`.
- [ ] 6.3 At finalization, record the maintainer's passing `just check` after the last code fix, or run it if delegated.
      Verify the recorded outcome before checking the Backlog verification item.

## Workflow follow-up

- Reconcile overlapping TASK-36 requirements against the latest canonical specs. Archive TASK-43's change with the
  implementation and finalize the Backlog record in the same PR.
