## Why

A reader inspecting a tag can see its properties and children, but must already know the action shortcuts to discover
what they can do to a node.

## What Changes

Show action grants on inspected tag definitions and let a reader inspect the live action signatures for the selected
outline node from its property list.

## Capabilities

### Modified Capabilities

- `source-actions` gains read-only action explanations in the property inspector.

## Impact

The core tag model, terminal property inspector and source action discovery supply these views. TASK-39 tracks workspace
edit preparation and preview.
