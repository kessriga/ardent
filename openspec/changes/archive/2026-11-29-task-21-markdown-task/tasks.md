# Tasks

## 1. Stored view entries and components

- [x] 1.1 Read schema-1 view entries and resolve anchors in the host under decisions 1, 2 and 4. Exercise a confirmed
      target, a renumbered sibling and an orphan, and verify that reading a valid fixture preserves its bytes.
- [x] 1.2 Bind the base stored view interface and the optional inline-properties export under the existing component
      limits. Exercise components with and without the export. Verify that the opted-in guest receives typed fields, the
      target format and only the anchored node’s source properties.
- [x] 1.3 Connect enabled view packages and their per-source view files to the CLI. Verify that an externally changed
      entry goes through `check`, and that a validation error reports the entry and preserves its data.

## 2. Markdown task plugin

- [x] 2.1 Implement and package `markdown-task` using the guest workflow in `guests/README.md`. Run guest tests for both
      checkbox states, a missing deadline, an ineligible node or format, and a non-text deadline. Load the built package
      through the production host.
- [x] 2.2 Add a `notes.md` fixture and a schema-1 view file with a valid ID, creation time, anchor and
      `fields.deadline`. Check that the anchor resolves to the second of two unchecked siblings and that the field
      reaches the guest as text.

## 3. Outline display and integration

- [x] 3.1 Combine the current view contributions with the open document’s source properties. Extend the browser tests to
      show both unchecked siblings and a plain item. Verify the deadline row appears only below the targeted checkbox,
      after `checked`.
- [x] 3.2 Exercise a change to the view file with the Markdown source unchanged. Verify a subsequent document load shows
      the new value. Reopen with the plugin disabled and with its package missing; check that `checked` remains visible
      and the view entry survives.
- [x] 3.3 Delete only the fixture project’s cache and reopen with the plugin enabled. Check that the same checkbox
      displays `2026-12-01` and compare both the source and the valid view file byte for byte.
- [x] 3.4 Document how to enable the package, where the fixture stores its deadline, and how to show it with Tab. Follow
      the README example against the packaged guest and fixture.

## 4. Verification

- [x] 4.1 Run `just check`, the guest checks and package rebuild in `guests/README.md`, the Markdown formatter on
      changed documentation, and `openspec validate --all --strict`. Verify TASK-21’s acceptance criteria against the
      results.

## Workflow follow-up

- Archive the OpenSpec change and finalize TASK-21 in the implementation PR.
