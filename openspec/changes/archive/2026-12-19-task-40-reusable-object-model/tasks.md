# Tasks for TASK-40

Use the [design](design.md) and [object model scenarios](specs/object-model/spec.md). During implementation and review
run `just check-fast` after each code or input change, including the last fix. Keep tests with the code that owns each
decision. Format only changed Markdown with `just fmt-md`.

## 1. Establish the baseline and standalone crate

- [x] 1.1 Capture TASK-64 behavior in comparison tests for tag order, optional and deferred applications, repeated view
      entries and Inspector grouping. Include a later directly listed owner and record the result against
      `outline-browser` before changing that caller.
- [x] 1.2 Add `crates/ardent-model` to the host build and its tests to `just check-fast`. Verify the crate builds
  independently and its dependency tree excludes Ardent crates, CEL, Wasmtime and terminal libraries.

## 2. Resolve members and typed values

- [x] 2.1 Implement the ordered prototype walk and qualified member identities. Test multiple roots, shared ancestors,
      missing prototypes, mixed cycles and same-name properties with different owners. Document lookup order.
- [x] 2.2 Add `Value`, the public `ValueType` trait and type registration. Test duplicate registration, typed equality,
      validation, formatting and parsing with built-ins and a native `Money`. Document typed access and errors.
- [x] 2.3 Support runtime composite declarations and field inspection. Test shared and independent fields, inherited
      constraints and required fields on `Person`, `Contactable`, `Taxpayer` and `Employee`.
- [x] 2.4 Reuse the walk for nominal assignment. Test both direct and mixed transitive paths, reverse assignments,
  unrelated identical fields and ordinary tags. Verify that `Person` still selects the property prototype.
- [x] 2.5 Round-trip a `Person` property containing an `Employee` in memory. Assert both identities and every field.
  Reject unknown or incompatible types and malformed payloads. Document the required declarations for decoding.
- [x] 2.6 Implement whole-value composite edits. Test rejection without mutation, ancestor changes after a local edit
      and restoration. Extend `AOM.md` with runtime types, nominal subtyping and the composite edit example.

## 3. Complete the independent example and review the boundary

- [x] 3.1 Resolve local and effective values with their origins. Test omission, explicit clears, restore, whole-list
  replacement, typed union, scalar rejection and absent versus empty lists. Check default selection only on request.
- [x] 3.2 Accept caller-supplied formula and provider results. Test calculated values, successful absence, typed empty
      values, failures and preservation of local inputs. Verify no evaluator or plugin runtime is needed.
- [x] 3.3 Combine child declarations and defaults by name and qualified member. Test a shared child, independent
  defaults, missing declarations and valid local overrides of zero, false and empty text.
- [x] 3.4 Resolve action choices, restrictions, requirements and rule membership. Test all grantors, a shared
  precondition, distinct same-name rules and an inherited action disabled locally.
- [x] 3.5 Add `examples/ticket.rs` in the model crate. Exercise the public API for both priorities, budget, employee,
      child, action and supplied calculation. Run it from `just check-fast` and check the values and origins in the
      design. Document the invocation and expected results in the crate guide.
- [x] 3.6 Review the public API, working example and caller map with the maintainer before migrating production callers.
      Record the agreed boundary and comparison results in TASK-40.

## 4. Migrate Ardent callers

- [x] 4.1 Add the dependency from `ardent-core` and adapt built-in, project and provider declarations in `tags`. Update
      both lockfiles. Compare type identity, property bases, field values, defaults and unavailable-provider errors with
      the baseline. Verify existing Range and DateTime examples still round-trip.
- [x] 4.2 Switch declaration lookup and assignment to the shared graph. Preserve the distinction between inspection and
      active contributions. Verify optional applications expose declarations without adding grants or requirements.
- [x] 4.3 Switch value lookup and computed inputs to the model. Compare local, replacement and union inputs on tags and
      nodes, including cleared formulas, inherited lists and caller-supplied results after reopening.
- [x] 4.4 Switch creation and named-child defaults. Test matching existing and derived children, outstanding required
      values and lack of unintended writes through the existing creation and browser fixtures.
- [x] 4.5 Switch grants, requirements and rules. Compare discovery and direct execution for disabled, unsupported and
      stale assignments. Verify a second grant cannot bypass a precondition or change the action's arguments.
- [x] 4.6 Use model origins in the Inspector. Compare both tag orders, a directly assigned declaring owner, independent
      view entries and edit targets after refresh. Resolve any discrepancy with the existing spec before switching the
      affected path.
- [x] 4.7 Remove displaced lookup paths after each comparison passes. Check the caller map against source and document
      the dependency direction and standalone example in the project guides.

## 5. Verify the integrated result

- [x] 5.1 Compare the TASK-64 fixtures through sync, inspection and reopen. Check permissions, commands, groups, hidden
      values after tag removal and reapplication, schema 1 files and recovery records. Investigate extra evaluations or
      provider starts on the 500-heading and 51-file fixtures.
- [x] 5.2 Verify the host and guest builds with both lockfiles. At finalization follow `guests/README.md` for native
  tests and release builds, rebuilding affected packages and checking existing plugin contracts.
- [x] 5.3 Review the full diff and all 19 Backlog criteria. Check the final `just check-fast` result, format changed
  Markdown, read TASK-40 back through Backlog and pass `openspec validate --all --strict`.

## Workflow follow-up

- At finalization the maintainer runs `just check` unless delegated. Record the passing result in TASK-40 before
  checking its verification item.
- Archive this change in the implementation PR, update the task reference and validate the resulting specs with
  `openspec validate --all --strict`.
