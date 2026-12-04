## 1. Function model and actions

- [x] 1.1 Read and set `rust.fn.return-type` on the function and remove its return child. Cover omitted, explicit unit
  and complex return types, nested declarations and comment preservation.
- [x] 1.2 Update agent plans and direct source actions to edit the function path. Verify that selecting a function shows
      its return-type grant, its permitted actions, and the written value.

## 2. Package and verify

- [x] 2.1 Rebuild the Rust component and align snapshots, examples and user documentation with its new layout.
- [x] 2.2 Verify guest and host behavior, run the project gates and validate the updated specifications.
