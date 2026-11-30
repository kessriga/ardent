## MODIFIED Requirements

### Requirement: Configure personal browser navigation

Ardent SHALL read optional `browser.keymap` and `browser.property_editor` settings from the existing schema-1 user
configuration. The editor setting SHALL accept `standard` (default) or `vim`. A keymap SHALL override navigation
bindings by context and action. Omitted actions SHALL retain their defaults. The reader guide SHALL list the defaults
and give a working remap.

#### Scenario: Change one shortcut

- **WHEN** a user adds the following settings to their user configuration and opens the browser

  ```yaml
  schema: 1
  browser:
    property_editor: vim
    keymap:
      focus:
        explorer: Ctrl+Left
  ```

- **THEN** Ctrl+Left replaces Ctrl+h for moving from either right pane to Explorer and the other focus shortcuts keep
  their defaults
- **AND** editing a writable value opens in Vim Normal mode

#### Scenario: Reuse a key across panes

- **WHEN** the reader assigns the same key to different movement actions in Outline and Source
- **THEN** pressing it performs only the action for the focused pane
