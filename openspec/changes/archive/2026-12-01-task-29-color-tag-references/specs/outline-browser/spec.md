## ADDED Requirements

### Requirement: Use assigned colors for tag references

The browser SHALL use each project's assigned tag color for that tag's references in the outline and property viewer.
This includes tag lists, individual tags, base tags, and matching child names in both the children list and its unfolded
rows. A displayed owner in a qualified property name SHALL use the owner's tag color. Selecting or wrapping a row SHALL
preserve these colors. Inline rows SHALL use their read-only or writable base style as soon as the reader opens them
with Tab.

#### Scenario: Follow a tag and its child

- **WHEN** a reader follows a colored tag from a node into its definition and inspects a child named for that tag
- **THEN** the tag and matching child name use the assigned color in collapsed and expanded rows
- **AND** ordinary text with the same spelling retains the property's base style

#### Scenario: Read a Markdown checkbox inline

- **WHEN** a reader presses Tab on a Markdown checkbox
- **THEN** its source-backed `checked` field appears gray in the outline and when selected with `e` or opened with `p`
- **AND** a nearby writable property retains its writable style
