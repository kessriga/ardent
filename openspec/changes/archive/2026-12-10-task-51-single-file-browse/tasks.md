# Tasks

## 1. Open a file

- [x] 1.1 Resolve an explicit path through user-installed format manifests. Test relative and absolute paths, a
      conflicting project pin, an ignored file, and the zero-match and multiple-match diagnostics.
- [x] 1.2 Build a single-file document from the selected bytes and format plugin. With a packaged Rust plugin, verify
      the selected function's preview, inherited properties and available source edits. Check that project tags and
      stored view entries are absent.
- [x] 1.3 Wire the optional path into the CLI and open the document in the outline pane. Exercise the command in a
      terminal inside and outside a project, verify both no-argument forms still open the project explorer, and check
      that explicit browsing leaves project files untouched. Add the verified invocation and plugin rule to the README.

## 2. Edit the source

- [x] 2.1 Resolve the primary edit against the selected node's supported grants. Test that the inspector and edit key
      agree for a Rust function name, a written body and a parameter container with no action.
- [x] 2.2 Share candidate verification and guarded source replacement. Rename a function, verify the resulting selection
      and source bytes, then exercise a stale draft and a replaced file. Check that failure preserves the intervening
      contents and that reloading a committed edit does not write twice.

## 3. Open the document from another view

- [x] 3.1 Expose the same open, edit and reload path to an in-process caller supplying a known format and optional
      candidate validator. Test an embedded caller opening the real file, inspecting a node with `p` and saving an edit.
- [x] 3.2 Exercise the validation boundary with a parseable candidate rejected by the caller. Verify that the validator
      receives the complete proposed file, the browser shows the reason, and disk contents and stored views remain
      intact.

## 4. Verify integration

- [x] 4.1 Run `just check-fast` during implementation and after the last review fix. Format changed Markdown with
      `just fmt-md`, read the task through Backlog, and run `openspec validate --all --strict`.
- [x] 4.2 At finalization, record the maintainer's passing `just check` after the final changes in the task summary.

## Workflow follow-up

- Archive the change in the implementation PR and verify the resulting specs.
