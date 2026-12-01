# Tasks

## 1. Tag definitions and named children

- [x] 1.1 Extend core definitions and project config with named children and independent extension permissions. Test
      each flag separately, reserved owners, invalid additions and inheritance through two bases. Document both config
      mappings beside the existing tag example.
- [x] 1.2 Resolve required names against direct children and keep declared labels stable in node paths. Add core tests
      for a missing child, a shared name, an existing source child and ordinary dotted positions.

## 2. Format host and Rust scan

- [x] 2.1 Expose the optional format declaration data through WIT and the host. Cover scanner-only components, stale
      declaration caches and an invalid function layout that retains the preceding structure. Update the guest interface
      documentation.
- [x] 2.2 Group Rust items before numbering scan results and property groups. Cover empty and generic functions,
      explicit unit returns, receivers, bodyless trait and extern signatures, nested body items and items inside
      parameter types. Verify preview bytes and inline values against the same source revision.
- [x] 2.3 Rebuild and package the Rust guest following `guests/README.md`. Update guest documentation and host
      snapshots. Check the packaged scan against the five function paths and the unchanged surrounding item paths.

## 3. Compose the outline and update examples

- [x] 3.1 Apply tag contributions during sync and browser refresh. Test adding, removing and reapplying a project tag
      without editing the source, including warm sync and cache rebuild. Verify assignment lookup, selection, stored
      view links and computed descendant input use the effective outline.
- [x] 3.2 Render a selectable child with no source and clear the previous preview. Add a browser test that selects the
      function body, selects the review child, then returns to the body.
- [x] 3.3 Update the README and tracked example project with a `#review` child and reviewer value on a Rust function.
      Exercise the same function without the assignment and with it. Verify five Rust children in both cases, a sixth
      child only with the tag, and identical Rust bytes. Check affected documented paths, snapshots and configuration
      examples.

## 4. Verification

- [x] 4.1 Run `just check-fast` after each fix to code or its inputs, including the final fix. Format changed prose with
      `just fmt-md`, read TASK-29 back through Backlog and validate with `openspec validate --all --strict`. Keep
      snapshot inputs out of Markdown formatting.

## Workflow follow-up

- Record the maintainer’s manual `just check` result for the final changes before checking the Backlog verification
  item.
- Archive the OpenSpec change in the implementation PR and verify the resulting specifications.
