## ADDED Requirements

### Requirement: Connect children in every foldable tree

In every foldable tree, the browser SHALL leave top-level rows free of connectors. It SHALL draw `├─` before a child
with a later sibling and `└─` before the last or only child. For each nested ancestor with a later sibling, the browser
SHALL continue `│` down that ancestor’s connector column. Other ancestor columns SHALL stay blank.

#### Scenario: Trace a directory through a nested branch

- **WHEN** a reader expands `src/` containing `render/` and `tree.rs`, then expands `render/` containing only `mod.rs`
- **THEN** Explorer shows `src/` without a connector, `├─▾ render/`, `│ └─mod.rs` and `└─tree.rs` in that order
- **AND** folding `render/` hides `mod.rs` and changes the directory prefix to `├─▸`

#### Scenario: Distinguish the last branch from its descendants

- **WHEN** the last child of an outline node has children of its own and the reader unfolds it
- **THEN** its elbow stays in place and the rows beneath it leave that elbow’s column blank
- **AND** its own children have connectors one level deeper

#### Scenario: Follow groups in catalogs and settings

- **WHEN** a reader unfolds a namespace in Tags or a provider in the Commands catalog
- **THEN** the last entry in that group has an elbow even if another group follows
- **WHEN** a reader opens Project Settings or User Settings and expands a provider
- **THEN** the provider has no connector and its child settings connect to it in display order

#### Scenario: Inspect nested properties and actions

- **WHEN** a reader unfolds a list in the Inspector or an action in the action list
- **THEN** the children show arms up to the final elbow, followed by their usual arrows or circles
- **AND** top-level group separators retain their existing layout

### Requirement: Determine connectors from the displayed hierarchy

The browser SHALL determine siblings after applying folds, visibility rules and inline rows, before limiting the tree to
the screen. It SHALL update connectors when the displayed hierarchy changes. Scrolling alone SHALL leave each row’s
connectors unchanged.

#### Scenario: Scroll past a parent

- **WHEN** a child fills the last line of a pane and a later sibling lies below the screen
- **THEN** the child has an arm
- **AND** scrolling its parent offscreen keeps the line through the child’s descendants until the sibling appears

#### Scenario: Fold children independently of inline properties

- **WHEN** a node shows one inline property followed by a child node
- **THEN** the property has an arm and the child has an elbow
- **WHEN** the reader folds the node with the property still open
- **THEN** the property gains an elbow and unfolding the node restores its arm

#### Scenario: Skip a hidden sibling

- **WHEN** the only node after a visible child under the same parent is an empty node hidden by the browser
- **THEN** the visible child has an elbow

### Requirement: Fit connectors into the existing indentation

The browser SHALL use muted connectors within the existing indentation, two terminal cells per level. It SHALL omit
outer levels first and draw only complete connectors. It SHALL preserve the columns of the selection cursor, fold
markers and labels. Wrapped lines SHALL continue the vertical guides for later siblings without repeating the arm or
elbow. Connectors SHALL leave selection, navigation, editing and text outside trees unchanged.

#### Scenario: Resize while editing

- **WHEN** a nested row has room for only one two-cell connector
- **THEN** the row keeps its own arm or elbow and omits the outer guides
- **AND** with less than two cells of indentation the row shows no connector
- **AND** the editing caret and dropdown still align with the value

#### Scenario: Page through a wrapped change

- **WHEN** a reader pages through a wrapped replacement in an edit preview or agent plan
- **THEN** only the first line of the row has an arm or elbow
- **AND** the active vertical guides and the selected row’s highlight continue even on a page starting mid-row
- **AND** folding a file hides the guides for its hidden targets

#### Scenario: Keep decoration out of content

- **WHEN** a reader browses a tree, opens a flat command menu, reads Source or views a plain-text transcript
- **THEN** only the tree receives connectors
- **AND** a connector never becomes part of a name, an editable value or the text of a proposed edit
