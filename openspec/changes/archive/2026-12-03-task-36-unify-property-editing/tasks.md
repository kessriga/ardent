## 1. Property display and inspection

- [x] 1.1 Rename the property declaration flag to `inline` and honor `show-when-empty` for missing property values.
- [x] 1.2 Use subject-specific titles and unqualified list entries and remove breadcrumbs.

## 2. Source editing

- [x] 2.1 Route common property edits to the same granted source action as agent edits. Remove the dedicated source
      property window.
- [x] 2.2 Verify edits with the packaged Rust plugin, including missing values, permission checks, stale revisions and
      sync recovery. Update documentation and run the project gates.
- [x] 2.3 Support a project-local empty-row override for an individual plugin property and verify it after reopening.
