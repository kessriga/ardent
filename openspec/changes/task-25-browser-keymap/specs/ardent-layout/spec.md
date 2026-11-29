# Browser preferences in user configuration

## ADDED Requirements

### Requirement: Configure personal browser navigation

Ardent SHALL read optional `browser.keymap` and `browser.property_editor` settings from the existing schema-1 user
configuration. The editor setting SHALL accept `standard` (default) or `vim`. A keymap SHALL override navigation
bindings by context and action. Omitted actions SHALL retain their defaults. The reader guide SHALL list the defaults
and give a working remap. Browser hints SHALL show the active bindings for the current context.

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

- **THEN** Ctrl+Left replaces Ctrl+h for moving from either right pane to Explorer, the other focus shortcuts keep their
  defaults, and the help for that action shows Ctrl+Left
- **AND** editing a writable value opens in Vim Normal mode

#### Scenario: Reuse a key across panes

- **WHEN** the reader assigns the same key to different movement actions in Outline and Source
- **THEN** pressing it performs only the action for the focused pane

### Requirement: Diagnose unusable browser bindings

The browser SHALL reject an unknown action, key or editing preset with a diagnostic identifying the setting. If a key
would invoke two actions in the same input context, the diagnostic SHALL identify the key and both actions. The reader
SHALL retain usable controls with the built-in defaults when the browser first loads invalid keymap settings.

#### Scenario: Assign a focus key to two actions

- **WHEN** both moving from Outline to Explorer and moving from Outline to Source use Ctrl+h
- **THEN** the browser names Ctrl+h and both conflicting actions and the default focus keys remain usable
