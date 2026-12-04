## Context

Decision 12 gives Ardent responsibility for action permission checks and source writes. A grant identifies a verb, a
target and the declaring tag. A plugin describes the exact arguments and constraints for a concrete node revision.

## Goals

Use the same grant declarations for inspection and permission checks. Reuse checked action discovery for the selected
node.

## Decisions

Show an expandable actions field in the tag definition. Group identical grants and show every granting tag, including
inherited ones. Describe set targets with qualified property declarations and create targets with child types. Use the
existing dialog worker to fetch live signatures when requested from the selected node’s property list.

## Risks

A grant alone cannot establish that a node supports an action. Show the selected node path and revision-checked results
in the live view. A hidden return child remains a distinct action target.
