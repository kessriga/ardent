# TASK-36 · Inherit action declarations

## Why

Inspecting a disabled action on a trait method loses the property, argument and granting tag that explain what the
method inherited. Rust statics expose a visibility modifier but lack the action that edits it on functions.

## What Changes

Show the declared action fields on a node alongside its contextual availability. Give Rust declarations that support a
visibility modifier a common prototype. Show the type and contributing tags of a tag definition in its property viewer.
Inset the property editor content one column on the right. Remove the open and closed inline-property triangles from
outline labels. Show the selected node’s actions when the reader expands its type or an assigned tag. Give `#root` the
primary `set-property name` action and let Rust offer it for named declarations. Preserve the original candidate paths
when a node with disabled actions moves ambiguously. On a receiver, open its written form with the outline edit key. On
a simple parameter, let the reader or agent toggle its binding’s mutability independently of its type.

**Breaking change.** Project and plugin declarations use `tags` for additional prototypes. The structural ancestor is
implicit. Remove a standalone `base: [tag]` from project YAML and change `base: [issue]` to `tags: [issue]`. Format
components that export tag declarations need rebuilding against the updated interface.

The CLI, inspector and hosted plans use the verb `set-property`. The source pane and multiline editor show Rust function
bodies without enclosing braces or their surrounding indentation.

## Capabilities

### Modified Capabilities

- `hosted-agent` uses the public action verb in approved plans.
- `source-actions` describes inherited grants on an instance.
- `format-components` defines the plugin tag declaration.
- `rust-format` supplies the common visibility declaration and implements its source action.
- `node-tags` describes the prototype relationships of tag definitions.
- `outline-browser` presents inherited fields and the tag hierarchy.
- `ardent-schemas` identifies the owner of the visibility property override.

## Impact

The Rust package, source action host, agent discovery and terminal property viewer consume the same qualified visibility
declaration. The project configuration uses the declaring prototype to set its display defaults.
