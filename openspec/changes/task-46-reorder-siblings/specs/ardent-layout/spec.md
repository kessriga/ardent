# Plugin tag namespaces

## ADDED Requirements

### Requirement: Declare plugin tag namespaces and view mixins

A format or view package MAY set `namespace` in `plugin.yaml`. The namespace SHALL follow the plugin name rules and
default to `name`. A view package MAY declare mixins under `tags`, keyed by local tag name. Each property's local name
SHALL identify a row emitted by the view plugin. A mixin MAY list qualified target types under `applies-to`. Ardent
SHALL add it as a required tag on each target type while the plugin is enabled. The host SHALL reject ambiguous row
bindings within one package.

#### Scenario: Enable a namespaced view

- **WHEN** a project enables the view package `markdown-task`, whose manifest sets `namespace: markdown` and declares a
  local mixin `task` with the property `deadline`
- **AND** the mixin declares `applies-to: [markdown.checkbox]`
- **THEN** the `tags` of `markdown.checkbox` include the required mixin `markdown.task`, and an emitted deadline row
  binds to `markdown.task.deadline`
- **AND** plugin selection, the stored view filename and the view key in formulas use `markdown-task`

#### Scenario: A field name belongs to two mixins in one view package

- **WHEN** a view manifest declares the row `deadline` under two different mixins
- **THEN** the host reports the ambiguous binding and preserves the existing view files
