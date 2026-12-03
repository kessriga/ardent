## Context

The return annotation supplies one optional value for a particular function. A parameter or generic parameter has its
own identity and position in a list. The outline can keep those lists and expose the return type alongside visibility on
the function.

## Decisions

- Read the written type from the function signature. An omitted annotation has no value, while `-> ()` has the text
  value `()`. Keep declarations nested inside a return-type expression selectable beneath their function.
- Remove the scanner capture and named child for `return`. Keep the `generic-params`, `params`, `where` and `body`
  children in source order.
- Give `rust.fn` the `set return-type` grant. Reuse the existing edit of the signature's bytes when the type changes or
  the annotation must be inserted. The function body can stay empty.
- Address the newly created function by the result of the create step. Approval and execution use that function's path
  and refreshed revision for the set step.

## Risks

Existing anchors and references to the removed child can become unresolved. The change provides no compatibility alias.
The shipped component and sample structure must match the plugin source so that sync rebuilds the outline.
