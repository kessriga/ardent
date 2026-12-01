## Context

The property viewer reserves footer space for declaration hints and a tag color preview.

## Goals / Non-Goals

Give property rows the available space. Keep the color sample useful when editing a tag.

## Decisions

Remove the hint rendering from `ardent-tui`. A valid tag color can use one row for its preview. Declaration editing
continues to resolve ownership through `ardent-core`.

## Risks / Trade-offs

The viewer no longer explains the scope of each edit. The guide describes project defaults and node overrides.
