# Tasks

## 1. Value declarations and packages

- [x] 1.1 Extend core declarations and schema-1 configuration. Test round trips for built-ins, qualified types and
  explicit value plugins. Check unknown types and existing files with no value plugins.
- [x] 1.2 Define the value component interface and host checks. Test valid metadata, mismatched identities, duplicate
      declarations, invalid fields and resource limits. Document the interface in `guests/README.md`.
- [x] 1.3 Build the datetime guest with Jiff. Test canonical parsing, invalid dates, year bounds, leap days, inverse
  operations and preservation of both absent and populated time fields. Verify the packaged component loads.

## 2. Package selection and distribution

- [x] 2.1 Read manifest dependencies and share resolution across init, sync and the browser. Test transitive and shared
      requirements, cycles, wrong kinds, broken pins, missing packages and old manifests.
- [x] 2.2 Show required rows and save explicit selections. Exercise fresh and repeated init in terminal tests, including
      cancellation, removing the last dependent, concurrent changes and preservation of unrelated settings.
- [x] 2.3 Include datetime in release inventories, installation scripts and package commands. Test both scopes and an
      update that needs a missing dependency. Verify failure preserves the previous package and retry succeeds.
- [x] 2.4 Update the README installation and selection examples. Check that selecting only a dependent plugin yields the
      documented configuration and names any missing dependency.

## 3. Typed property editing

- [x] 3.1 Resolve provider fields through property declarations and render them in the inspector. Save and reopen a
  typed project property on a Rust node alongside a Boolean and verify the node type and tags.
- [x] 3.2 Declare both Markdown task dependencies and change the deadline type. Route date validation through datetime
      and preserve view ownership. Test first save, invalid drafts, legacy text, multiple entries, stale edits, missing
      providers and restoration. Rebuild the guest package and verify the README deadline example.
- [x] 3.3 Update example packages and fixtures. Verify the example opens after a cache rebuild with the same source and
      view bytes and a date-only value with time unset.

## 4. CEL operations

- [x] 4.1 Add typed property inputs and value calls to the computed interface, guest and host. Rebuild the embedded
      component. Test nested calls, field access, typed results, wrong arguments, conflicting functions and budget
      limits.
- [x] 4.2 Track view and provider dependencies. Test edit and package refresh, unset and ambiguous inputs, legacy
  presence counts and independent results after a failed calculation.
- [x] 4.3 Document both CEL operations. Run the examples against a stored leap-day boundary and verify the results and
      byte-for-byte preservation of source and view data after reopening.

## 5. Integration and review

- [x] 5.1 Exercise a fresh installation and an existing project upgraded without rerunning init. Verify that sync and
      the browser agree on the enabled plugins and that both projects can evaluate the deadline examples.
- [x] 5.2 Follow `guests/README.md` for guest checks and package rebuilds. Run `just check-fast` during implementation
  and after each review fix. Format changed Markdown, read back TASK-32 and run `openspec validate --all --strict`.
- [x] 5.3 After review, record the maintainer's passing `just check` for the final changes in TASK-32. Run the full gate
      here only if delegated.

## Workflow follow-up

- Archive the change in the implementation PR and verify the merged specifications.
