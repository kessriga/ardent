## Context

The browser already exposes declarations through `p` on a property and `t` on its tag. Inline rows use the declaration's
Boolean `visible` setting. Short property declarations omit it and default to false.

## Goals / Non-Goals

Support editing this setting wherever the browser inspects the same project declaration. This change covers one display
setting. Editing tag hierarchies or changing a property's value type requires separate design.

## Decisions

Resolve the owner using the qualified property name. A tag can inherit a property or share its short name with another
declaration. Only a member declared in the project's tag definitions or extensions has a writable project location.

Use the existing editor and locked project configuration save path. Expand a shorthand member when needed and preserve
its type, description and neighboring settings. Compare the original setting with the latest project configuration
before writing it. Refresh the browser from the saved configuration.

## Risks / Trade-offs

Editing an inherited declaration changes every use. The declaration path identifies the owner and the user guide
explains the scope. Hiding the active inline row can remove the return destination, so navigation must retain a valid
selection.
