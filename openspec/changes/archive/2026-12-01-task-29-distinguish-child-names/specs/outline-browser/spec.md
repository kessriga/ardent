## MODIFIED Requirements

### Requirement: Use assigned colors for tag references

The browser SHALL use assigned tag colors for tag references in the outline and property viewer, including tag lists,
base tags and displayed owners of qualified properties. Selected and wrapped rows SHALL preserve these colors. Child
names SHALL use the row's base style in collapsed and expanded lists. Inline rows SHALL use their read-only or writable
base style as soon as the reader opens them with Tab.

#### Scenario: Follow a tag and its child

- **WHEN** a reader follows a colored tag from a node into its definition and inspects a child named for that tag
- **THEN** the tag uses its assigned color and the child name uses the ordinary row color in collapsed and expanded rows
- **AND** ordinary text with the same spelling retains the property's base style

#### Scenario: Read a Markdown checkbox inline

- **WHEN** a reader presses Tab on a Markdown checkbox
- **THEN** its source-backed `checked` field appears gray in the outline and when selected with `e` or opened with `p`
- **AND** a nearby writable property retains its writable style
