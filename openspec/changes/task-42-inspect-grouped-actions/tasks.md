# Tasks

## 1. Resolve action properties and choices

- [ ] 1.1 Extend core action metadata with the inherited root fields, typed common fields and the two allowed lists.
  Test their types, ordered argument names, qualified references and declaring tags in the tag catalog.
- [ ] 1.2 Resolve the local and inherited choices of every packaged Rust and Markdown type. Compare both lists against
      their grants, including empty lists, duplicate inheritance paths, assigned tags and a same-named unrelated
      property. If guest inputs change, test and rebuild the affected release packages following `guests/README.md`.
- [ ] 1.3 Join tag grants, plugin support and saved restrictions on the reviewed revision for each concrete target. Test
      two descendant targets with the same property, an unsupported trait method and a reopened project with an old
      grant or restriction spelling. Verify a direct request cannot bypass any of those restrictions.

## 2. Inspect and invoke in the browser

- [ ] 2.1 Connect action rows and both kinds of list references to property viewer navigation. Exercise
  `set-property → allowed-properties → visibility` and `create-node → allowed-types → rust.fn` in terminal tests.
  Verify closing each level restores selection and folds, including for a disabled choice.
- [ ] 2.2 Group the action list by verb and start an editor or creation draft only from an enabled choice. Cover
      singleton groups, multiple choices, a disabled choice and cancellation. Verify the concrete target, existing
      delete confirmation and the receiver and body `e` shortcuts.
- [ ] 2.3 Update the README's reader examples. Walk through inspecting a declaration with `p`, then opening the action
      list with `a` and starting the chosen edit with Enter.

## 3. Expose the same choices to the hosted agent

- [ ] 3.1 Return both structured lists from hosted discovery and update the agent instructions to use their choices.
      Test the required parameters, order, constraints, grant origins, enabled state and target paths against reader
      discovery.
- [ ] 3.2 Verify a reviewed create-then-set plan uses the created node as its second target. Test rejection after a
  permission or revision change, denial of a disabled choice and compatibility with direct CLI arguments.

## 4. Verify the combined change

- [ ] 4.1 Run `just check-fast` after code or test-input changes, including the final review fix. Format changed
  documentation with `just fmt-md` and validate the specs with `openspec validate --all --strict`.
- [ ] 4.2 At finalization, record the maintainer's passing manual `just check` after the last fix in TASK-42. Read the
      updated task back with the Backlog CLI before checking its verification item.

## Workflow follow-up

- Reconcile the overlapping task 36 requirements against their latest text before archiving this change in the feature
  PR. Validate the resulting specs and close TASK-42 with its final summary.
