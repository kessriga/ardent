//! Compile personal navigation bindings for browser input and the file-opening prompt.

use std::collections::HashMap;
use std::error::Error;
use std::fmt;
use std::sync::LazyLock;

use ardent_core::config::BrowserPreferences;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Context {
    Explorer,
    Outline,
    Source,
    Properties,
    Inspector,
    Editor,
}

impl Context {
    const ALL: [Self; 6] = [
        Self::Explorer,
        Self::Outline,
        Self::Source,
        Self::Properties,
        Self::Inspector,
        Self::Editor,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Explorer => "explorer",
            Self::Outline => "outline",
            Self::Source => "source",
            Self::Properties => "properties",
            Self::Inspector => "property inspector",
            Self::Editor => "editor",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    ToggleHints,
    FocusExplorer,
    FocusLastRight,
    FocusSource,
    FocusOutline,
    SwitchFocus,
    Previous,
    Next,
    Left,
    Right,
    Open,
    ToggleBranch,
    Fold,
    Unfold,
    ToggleGroup,
    ToggleGroups,
    CollapseAll,
    PreviousSibling,
    NextSibling,
    MoveSiblingUp,
    MoveSiblingDown,
    Parent,
    FirstChild,
    ToggleProperties,
    CreateChild,
    AddProperty,
    AppendListItem,
    RunCommand,
    DeleteProperty,
    UnsetValue,
    RestoreValue,
    Delete,
    AskAgent,
    ComposeAgent,
    ShowProperties,
    ShowTag,
    BrowseTags,
    BrowseSettings,
    BrowseCommands,
    BrowseErrors,
    SemanticRename,
    AssignTag,
    ShowActions,
    Edit,
    ViewText,
    MinimizeNeighbor,
    HalfPageUp,
    HalfPageDown,
    PageUp,
    PageDown,
}

use Action::*;
use KeyCode::{
    BackTab, Char, Down, Enter, Left as ArrowLeft, PageDown as PgDn, PageUp as PgUp,
    Right as ArrowRight, Tab, Up,
};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct Chord(KeyCode, KeyModifiers);

const fn key(code: KeyCode) -> Chord {
    Chord(code, KeyModifiers::NONE)
}

const fn ctrl(letter: char) -> Chord {
    Chord(Char(letter), KeyModifiers::CONTROL)
}

// Windows has already applied Shift, Caps Lock and the keyboard layout to printable letters.
#[cfg(any(windows, test))]
pub(super) fn windows_text_event(mut event: KeyEvent) -> KeyEvent {
    if event.modifiers == KeyModifiers::SHIFT && matches!(event.code, Char(c) if c.is_alphabetic())
    {
        event.modifiers.remove(KeyModifiers::SHIFT);
    }
    event
}

pub(super) fn normalize_event(mut event: KeyEvent) -> KeyEvent {
    let Chord(code, modifiers) = Chord::normalize(event.code, event.modifiers);
    event.code = code;
    event.modifiers = modifiers;
    event
}

impl Chord {
    fn normalize(mut code: KeyCode, mut modifiers: KeyModifiers) -> Self {
        match code {
            BackTab => modifiers.remove(KeyModifiers::SHIFT),
            Tab if modifiers.contains(KeyModifiers::SHIFT) => {
                code = BackTab;
                modifiers.remove(KeyModifiers::SHIFT);
            }
            Char('i') if modifiers == KeyModifiers::CONTROL => return key(Tab),
            Char('m') if modifiers == KeyModifiers::CONTROL => return key(Enter),
            Char(letter) if modifiers.contains(KeyModifiers::SHIFT) && letter.is_alphabetic() => {
                let mut uppercase = letter.to_uppercase();
                if let Some(first) = uppercase.next()
                    && uppercase.next().is_none()
                {
                    code = Char(first);
                }
                modifiers.remove(KeyModifiers::SHIFT);
            }
            _ => {}
        }
        Self(code, modifiers)
    }

    fn parse(label: &str) -> Option<Self> {
        let mut name = label;
        let mut modifiers = KeyModifiers::NONE;
        while let Some((prefix, rest)) = name.split_once('+') {
            if prefix.is_empty() {
                break;
            }
            let modifier = match prefix.to_ascii_lowercase().as_str() {
                "ctrl" => KeyModifiers::CONTROL,
                "alt" => KeyModifiers::ALT,
                "shift" => KeyModifiers::SHIFT,
                _ => return None,
            };
            if modifiers.contains(modifier) {
                return None;
            }
            modifiers.insert(modifier);
            name = rest;
        }
        let mut chars = name.chars();
        let first = chars.next()?;
        let code = if chars.next().is_none() {
            if first.is_control() {
                return None;
            }
            let letter = if modifiers.contains(KeyModifiers::CONTROL)
                && !modifiers.contains(KeyModifiers::SHIFT)
            {
                first.to_ascii_lowercase()
            } else {
                first
            };
            Char(letter)
        } else {
            match name.to_ascii_lowercase().as_str() {
                "space" => Char(' '),
                "up" => Up,
                "down" => Down,
                "left" => ArrowLeft,
                "right" => ArrowRight,
                "enter" => Enter,
                "escape" | "esc" => KeyCode::Esc,
                "tab" => Tab,
                "backtab" => BackTab,
                "pageup" => PgUp,
                "pagedown" => PgDn,
                "backspace" => KeyCode::Backspace,
                "delete" => KeyCode::Delete,
                "home" => KeyCode::Home,
                "end" => KeyCode::End,
                "insert" => KeyCode::Insert,
                f if f.starts_with('f') => {
                    KeyCode::F(f[1..].parse::<u8>().ok().filter(|n| (1..=24).contains(n))?)
                }
                _ => return None,
            }
        };
        Some(Self::normalize(code, modifiers))
    }

    fn diagnostic_name(self) -> String {
        if self == key(Tab) {
            "Tab (Ctrl+i)".into()
        } else if self == key(Enter) {
            "Enter (Ctrl+m)".into()
        } else {
            self.to_string()
        }
    }

    fn reserved(self, context: Context) -> Option<&'static str> {
        if matches!(context, Context::Properties | Context::Inspector) && self == key(Char('q')) {
            return Some("close property viewer");
        }
        if self == ctrl('c') || (context != Context::Editor && self == key(Char('q'))) {
            return Some("quit");
        }
        if self == key(KeyCode::Esc) {
            return Some("cancel/close");
        }
        if context == Context::Editor && (self.1 - KeyModifiers::SHIFT).is_empty() {
            return match self.0 {
                Enter => Some("save"),
                Char(_) => Some("text entry"),
                ArrowLeft
                | ArrowRight
                | KeyCode::Home
                | KeyCode::End
                | KeyCode::Delete
                | KeyCode::Backspace => Some("edit value"),
                _ => None,
            };
        }
        None
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (modifier, name) in [
            (KeyModifiers::CONTROL, "Ctrl+"),
            (KeyModifiers::ALT, "Alt+"),
            (KeyModifiers::SHIFT, "Shift+"),
        ] {
            if self.1.contains(modifier) {
                f.write_str(name)?
            }
        }
        match self.0 {
            Enter => f.write_str("Enter"),
            BackTab => f.write_str("Shift+Tab"),
            PgUp => f.write_str("PageUp"),
            PgDn => f.write_str("PageDown"),
            KeyCode::Backspace => f.write_str("Backspace"),
            KeyCode::Delete => f.write_str("Delete"),
            code => code.fmt(f),
        }
    }
}

struct Command {
    group: &'static str,
    name: &'static str,
    action: Action,
}

impl Command {
    fn applies(&self, context: Context) -> bool {
        if context == Context::Inspector {
            return self.group == "properties"
                || self.action == ToggleHints
                || (self.group == "outline"
                    && matches!(self.action, ShowProperties | PageUp | PageDown));
        }
        match self.action {
            ToggleGroup | ToggleGroups => false,
            ToggleHints => context != Context::Editor,
            FocusExplorer => context != Context::Explorer,
            FocusLastRight => context == Context::Explorer,
            FocusSource => matches!(
                context,
                Context::Outline | Context::Properties | Context::Editor
            ),
            FocusOutline => context == Context::Source,
            SwitchFocus => true,
            MinimizeNeighbor if self.group == "outline" && context == Context::Properties => true,
            ShowProperties | ToggleProperties if context == Context::Properties => {
                self.group == "outline"
            }
            PageUp | PageDown
                if self.group == "outline"
                    && matches!(context, Context::Properties | Context::Editor) =>
            {
                true
            }
            _ => self.group == context.name(),
        }
    }
}

macro_rules! commands {
    ($( $group:literal { $( $id:literal => $action:ident, )+ } )+) => {
        &[ $( $(Command {group: $group, name: $id, action: $action},)+ )+ ]
    }
}

const COMMANDS: &[Command] = commands! {
    "navigation" {
        "toggle_hints" => ToggleHints,
    }
    "focus" {
        "explorer" => FocusExplorer,
        "last_right" => FocusLastRight,
        "source" => FocusSource,
        "outline" => FocusOutline,
        "switch" => SwitchFocus,
    }
    "explorer" {
        "show_tags" => BrowseTags,
        "show_settings" => BrowseSettings,
        "show_commands" => BrowseCommands,
        "show_errors" => BrowseErrors,
        "previous" => Previous,
        "next" => Next,
        "left" => Left,
        "right" => Right,
        "open" => Open,
        "fold" => Fold,
        "unfold" => Unfold,
        "toggle_branch" => ToggleBranch,
        "collapse_all" => CollapseAll,
        "page_up" => PageUp,
        "page_down" => PageDown,
    }
    "outline" {
        "show_tags" => BrowseTags,
        "show_settings" => BrowseSettings,
        "show_commands" => BrowseCommands,
        "show_errors" => BrowseErrors,
        "assign_tag" => AssignTag,
        "previous" => Previous,
        "next" => Next,
        "left" => Left,
        "right" => Right,
        "previous_sibling" => PreviousSibling,
        "next_sibling" => NextSibling,
        "move_sibling_up" => MoveSiblingUp,
        "move_sibling_down" => MoveSiblingDown,
        "parent" => Parent,
        "first_child" => FirstChild,
        "fold" => Fold,
        "unfold" => Unfold,
        "toggle_branch" => ToggleBranch,
        "collapse_all" => CollapseAll,
        "show_properties" => ShowProperties,
        "toggle_properties" => ToggleProperties,
        "edit" => Edit,
        "create_child" => CreateChild,
        "delete" => Delete,
        "show_actions" => ShowActions,
        "run_command" => RunCommand,
        "semantic_rename" => SemanticRename,
        "ask_agent" => AskAgent,
        "compose_agent" => ComposeAgent,
        "minimize_neighbor" => MinimizeNeighbor,
        "page_up" => PageUp,
        "page_down" => PageDown,
    }
    "source" {
        "show_errors" => BrowseErrors,
        "show_properties" => ShowProperties,
        "toggle_properties" => ToggleProperties,
        "previous" => Previous,
        "next" => Next,
        "left" => Left,
        "right" => Right,
        "half_page_up" => HalfPageUp,
        "half_page_down" => HalfPageDown,
        "page_up" => PageUp,
        "page_down" => PageDown,
        "minimize_neighbor" => MinimizeNeighbor,
    }
    "properties" {
        "compose_agent" => ComposeAgent,
        "view_text" => ViewText,
        "unset_value" => UnsetValue,
        "restore_value" => RestoreValue,
        "append_list_item" => AppendListItem,
        "run_command" => RunCommand,
        "add_property" => AddProperty,
        "delete_property" => DeleteProperty,
        "show_tag" => ShowTag,
        "fold" => Fold,
        "unfold" => Unfold,
        "toggle_group" => ToggleGroup,
        "toggle_groups" => ToggleGroups,
        "previous" => Previous,
        "next" => Next,
        "edit" => Edit,
    }
};

#[derive(Clone)]
struct Binding {
    command: &'static Command,
    keys: Vec<Chord>,
}

#[derive(Clone)]
pub(crate) struct Keymap {
    bindings: Vec<Binding>,
}

const BUNDLED_KEYMAP: &str = include_str!("../default-keymap.yaml");

impl Default for Keymap {
    fn default() -> Self {
        static BUNDLED: LazyLock<Keymap> = LazyLock::new(|| {
            let defaults = BrowserPreferences::from_yaml(BUNDLED_KEYMAP)
                .expect("bundled keymap must be valid browser configuration");
            let bindings = COMMANDS
                .iter()
                .map(|command| Binding {
                    command,
                    keys: Vec::new(),
                })
                .collect();
            Keymap { bindings }
                .with_bindings(&defaults)
                .expect("bundled key bindings must resolve without conflicts")
        });
        BUNDLED.clone()
    }
}

/// Identifies the preference that prevents the browser from installing a personal keymap.
#[derive(Debug)]
pub(crate) struct BindingError(String);

impl fmt::Display for BindingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for BindingError {}

impl Keymap {
    pub(crate) fn new(preferences: &BrowserPreferences) -> Result<Self, BindingError> {
        Keymap::default().with_bindings(preferences)
    }

    fn with_bindings(mut self, preferences: &BrowserPreferences) -> Result<Self, BindingError> {
        let mut personal_keys = Vec::new();
        for (group, overrides) in &preferences.keymap {
            if !COMMANDS.iter().any(|command| command.group == group) {
                return Err(BindingError(format!(
                    "unknown browser.keymap context {group:?}"
                )));
            }
            for (name, keys) in overrides {
                let Some(binding) = self
                    .bindings
                    .iter_mut()
                    .find(|b| b.command.group == group && b.command.name == name)
                else {
                    return Err(BindingError(format!(
                        "unknown action browser.keymap.{group}.{name}"
                    )));
                };
                binding.keys = keys
                    .as_slice()
                    .iter()
                    .map(|key| {
                        Chord::parse(key).ok_or_else(|| {
                            BindingError(format!(
                                "unknown key {key:?} for browser.keymap.{group}.{name}"
                            ))
                        })
                    })
                    .collect::<Result<_, _>>()?;
                personal_keys.extend(binding.keys.iter().map(|key| (binding.command, *key)));
            }
        }
        // Adding a default shortcut must preserve existing personal bindings in overlapping contexts.
        for binding in &mut self.bindings {
            if (matches!(
                binding.command.action,
                AskAgent | ComposeAgent | ViewText | BrowseErrors
            ) || (binding.command.group == "outline" && binding.command.action == RunCommand))
                && !preferences
                    .keymap
                    .get(binding.command.group)
                    .is_some_and(|group| group.contains_key(binding.command.name))
            {
                binding.keys.retain(|key| {
                    !personal_keys.iter().any(|(command, other)| {
                        key == other
                            && Context::ALL.into_iter().any(|context| {
                                command.applies(context) && binding.command.applies(context)
                            })
                    })
                });
            }
        }
        for context in Context::ALL {
            self.check_conflicts(context)?
        }
        Ok(self)
    }

    fn check_conflicts(&self, context: Context) -> Result<(), BindingError> {
        let mut seen = HashMap::<Chord, &Command>::new();
        for binding in self.active(context) {
            let command = binding.command;
            for &key in &binding.keys {
                if let Some(fixed) = key.reserved(context) {
                    return Err(BindingError(format!(
                        "{} conflicts in {}: {}.{} and {fixed}",
                        key.diagnostic_name(),
                        context.name(),
                        command.group,
                        command.name
                    )));
                }
                if let Some(other) = seen.insert(key, command)
                    && command.action != other.action
                {
                    return Err(BindingError(format!(
                        "{} conflicts in {}: {}.{} and {}.{}",
                        key.diagnostic_name(),
                        context.name(),
                        other.group,
                        other.name,
                        command.group,
                        command.name
                    )));
                }
            }
        }
        Ok(())
    }

    fn active(&self, context: Context) -> impl Iterator<Item = &Binding> {
        self.bindings
            .iter()
            .filter(move |b| b.command.applies(context))
    }

    pub(crate) fn resolve(&self, context: Context, event: KeyEvent) -> Option<Action> {
        let chord = Chord::normalize(event.code, event.modifiers);
        let lookup = |chord| {
            self.active(context)
                .find(|binding| binding.keys.contains(&chord))
                .map(|binding| binding.command.action)
        };
        lookup(chord).or_else(|| match chord {
            // Some keyboards report the printed symbol and the Shift used to type it.
            Chord(Char(c), KeyModifiers::SHIFT) if !c.is_whitespace() && !c.is_control() => {
                lookup(key(Char(c)))
            }
            _ => None,
        })
    }

    pub(crate) fn primary_key(&self, context: Context, action: Action) -> Option<String> {
        self.active(context)
            .find(|binding| binding.command.action == action)?
            .keys
            .first()
            .map(ToString::to_string)
    }

    /// A compact label using each command's primary binding in the active context.
    pub(crate) fn hint(&self, context: Context, actions: &[Action], label: &str) -> Option<String> {
        let keys = actions
            .iter()
            .filter_map(|&action| self.primary_key(context, action))
            .collect::<Vec<_>>();
        if keys.is_empty() {
            return None;
        }
        let separator = if keys.iter().all(|key| key.chars().count() == 1) {
            ""
        } else {
            "/"
        };
        Some(format!("{} {label}", keys.join(separator)))
    }

    pub(crate) fn list_hints(&self, inspect: &[(Action, &str)]) -> Vec<String> {
        let mut hints: Vec<_> = [
            self.hint(Context::Properties, &[Next, Previous], "move"),
            self.hint(Context::Properties, &[Fold, Unfold], "fold"),
        ]
        .into_iter()
        .flatten()
        .collect();
        hints.extend(
            inspect
                .iter()
                .filter_map(|&(action, label)| self.hint(Context::Inspector, &[action], label)),
        );
        hints.push("q/Esc close".into());
        hints
    }

    pub(crate) fn keys(&self, context: Context, action: Action) -> String {
        self.active(context)
            .find(|b| b.command.action == action)
            .map(|b| {
                b.keys
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::config::BindingKeys;

    fn remap(prefs: &mut BrowserPreferences, group: &str, action: &str, key: &str) {
        prefs
            .keymap
            .entry(group.into())
            .or_default()
            .insert(action.into(), BindingKeys::One(key.into()));
    }

    #[test]
    fn bundled_keymap_lists_every_command_including_unbound_ones() {
        let defaults = BrowserPreferences::from_yaml(BUNDLED_KEYMAP).expect("bundled settings");
        for command in COMMANDS {
            assert!(
                defaults.keymap[command.group].contains_key(command.name),
                "missing {}.{}",
                command.group,
                command.name
            );
        }
    }

    #[test]
    fn new_agent_defaults_yield_to_existing_personal_bindings() -> Result<(), BindingError> {
        let mut prefs = BrowserPreferences::default();
        remap(&mut prefs, "outline", "ask_agent", ":");
        remap(&mut prefs, "outline", "parent", "G");
        remap(&mut prefs, "source", "next", "x");
        let map = Keymap::new(&prefs)?;
        assert_eq!(
            map.resolve(Context::Outline, Char(':').into()),
            Some(AskAgent)
        );
        assert_eq!(
            map.resolve(Context::Outline, Char('G').into()),
            Some(Parent)
        );
        assert_eq!(map.resolve(Context::Source, Char('x').into()), Some(Next));
        assert!(map.keys(Context::Outline, ComposeAgent).is_empty());
        remap(&mut prefs, "outline", "compose_agent", ":");
        assert!(Keymap::new(&prefs).is_err());
        Ok(())
    }

    #[test]
    fn agent_shortcuts_can_be_remapped_independently() -> Result<(), BindingError> {
        let mut prefs = BrowserPreferences::default();
        remap(&mut prefs, "outline", "compose_agent", ";");
        remap(&mut prefs, "outline", "ask_agent", "g");
        let map = Keymap::new(&prefs)?;
        for (c, action) in [
            (';', Some(Action::ComposeAgent)),
            ('g', Some(Action::AskAgent)),
            (':', None),
            ('G', None),
        ] {
            assert_eq!(
                map.resolve(Context::Outline, KeyCode::Char(c).into()),
                action
            );
        }
        Ok(())
    }

    #[test]
    fn bar_remaps_preserve_personal_property_shortcuts() -> Result<(), BindingError> {
        let mut prefs = BrowserPreferences::default();
        remap(&mut prefs, "properties", "previous", ":");
        let map = Keymap::new(&prefs)?;
        assert_eq!(map.keys(Context::Outline, ComposeAgent), ":");
        assert!(map.keys(Context::Properties, ComposeAgent).is_empty());
        remap(&mut prefs, "properties", "compose_agent", ";");
        let map = Keymap::new(&prefs)?;
        for context in [Context::Properties, Context::Inspector] {
            assert_eq!(map.resolve(context, Char(':').into()), Some(Previous));
            assert_eq!(map.resolve(context, Char(';').into()), Some(ComposeAgent));
        }
        Ok(())
    }

    #[test]
    fn view_text_respects_existing_property_bindings_and_remaps() -> Result<(), BindingError> {
        let mut prefs = BrowserPreferences::default();
        remap(&mut prefs, "properties", "previous", "v");
        let map = Keymap::new(&prefs)?;
        assert_eq!(
            map.resolve(Context::Inspector, Char('v').into()),
            Some(Previous)
        );
        remap(&mut prefs, "properties", "view_text", "w");
        let map = Keymap::new(&prefs)?;
        assert_eq!(
            map.resolve(Context::Properties, Char('w').into()),
            Some(ViewText)
        );
        Ok(())
    }

    #[test]
    fn error_outline_yields_to_personal_bindings() -> Result<(), BindingError> {
        let mut prefs = BrowserPreferences::default();
        remap(&mut prefs, "outline", "parent", "E");
        let map = Keymap::new(&prefs)?;
        assert_eq!(
            map.resolve(Context::Outline, Char('E').into()),
            Some(Parent)
        );
        assert!(map.keys(Context::Outline, BrowseErrors).is_empty());
        for context in [Context::Explorer, Context::Source] {
            assert_eq!(map.resolve(context, Char('E').into()), Some(BrowseErrors));
        }
        remap(&mut prefs, "outline", "show_errors", "B");
        assert_eq!(
            Keymap::new(&prefs)?.resolve(Context::Outline, Char('B').into()),
            Some(BrowseErrors)
        );
        Ok(())
    }

    #[test]
    fn tree_panes_share_vim_navigation_and_explorer_arrows_are_unbound() {
        let map = Keymap::default();
        for context in [Context::Explorer, Context::Outline] {
            for (letter, action) in [('j', Next), ('k', Previous), ('h', Fold), ('l', Unfold)] {
                assert_eq!(
                    map.resolve(context, KeyEvent::from(Char(letter))),
                    Some(action)
                );
            }
        }
        for arrow in [Up, Down, ArrowLeft, ArrowRight] {
            assert_eq!(map.resolve(Context::Explorer, KeyEvent::from(arrow)), None);
        }
    }

    #[test]
    fn menu_bindings_preserve_personal_keys_and_follow_the_target() -> Result<(), BindingError> {
        let mut prefs = BrowserPreferences::default();
        remap(&mut prefs, "outline", "edit", ">");
        let map = Keymap::new(&prefs)?;
        assert_eq!(map.resolve(Context::Outline, Char('>').into()), Some(Edit));
        assert!(map.keys(Context::Outline, RunCommand).is_empty());
        assert_eq!(map.keys(Context::Properties, RunCommand), ">");
        remap(&mut prefs, "outline", "run_command", "M");
        remap(&mut prefs, "properties", "run_command", "U");
        let map = Keymap::new(&prefs)?;
        for (context, key) in [
            (Context::Outline, 'M'),
            (Context::Properties, 'U'),
            (Context::Inspector, 'U'),
        ] {
            assert_eq!(map.resolve(context, Char(key).into()), Some(RunCommand));
            assert_eq!(
                map.hint(context, &[RunCommand], "menu"),
                Some(format!("{key} menu"))
            );
        }
        assert_eq!(map.resolve(Context::Editor, Char('>').into()), None);
        Ok(())
    }

    #[test]
    fn source_actions_and_creation_belong_to_outline_nodes() -> Result<(), BindingError> {
        let map = Keymap::default();
        for (letter, action, property_action) in [
            ('A', Some(ShowActions), None),
            ('a', None, Some(AppendListItem)),
            ('>', Some(RunCommand), Some(RunCommand)),
            ('o', Some(CreateChild), Some(AddProperty)),
            ('d', Some(Delete), Some(DeleteProperty)),
        ] {
            let key = KeyEvent::from(Char(letter));
            assert_eq!(map.resolve(Context::Outline, key), action);
            assert_eq!(map.resolve(Context::Properties, key), property_action);
            assert_eq!(map.resolve(Context::Inspector, key), property_action);
        }
        let mut prefs = BrowserPreferences::default();
        remap(&mut prefs, "outline", "show_actions", "x");
        remap(&mut prefs, "outline", "delete", "D");
        remap(&mut prefs, "properties", "append_list_item", "A");
        let map = Keymap::new(&prefs)?;
        for context in [Context::Inspector, Context::Properties] {
            assert_eq!(map.resolve(context, Char('a').into()), None);
            assert_eq!(map.resolve(context, Char('A').into()), Some(AppendListItem));
            assert_eq!(map.resolve(context, Char('o').into()), Some(AddProperty));
        }
        assert_eq!(
            map.resolve(Context::Outline, KeyEvent::from(Char('x'))),
            Some(ShowActions)
        );
        assert_eq!(
            map.resolve(Context::Outline, KeyEvent::from(Char('D'))),
            Some(Delete)
        );
        assert_eq!(
            map.resolve(Context::Outline, KeyEvent::from(Char('d'))),
            None
        );
        Ok(())
    }

    #[test]
    fn tab_bindings_distinguish_the_inspector_from_inline_and_pane_navigation()
    -> Result<(), BindingError> {
        let defaults = Keymap::new(&BrowserPreferences::default())?;
        assert_eq!(
            defaults.resolve(Context::Inspector, Tab.into()),
            Some(ToggleGroup)
        );
        for shifted in [
            KeyEvent::from(BackTab),
            KeyEvent::new(Tab, KeyModifiers::SHIFT),
        ] {
            assert_eq!(
                defaults.resolve(Context::Inspector, shifted),
                Some(ToggleGroups)
            );
            for context in [
                Context::Properties,
                Context::Outline,
                Context::Source,
                Context::Editor,
            ] {
                assert_eq!(defaults.resolve(context, shifted), Some(SwitchFocus));
            }
        }
        for context in [Context::Properties, Context::Outline, Context::Source] {
            assert_eq!(
                defaults.resolve(context, Tab.into()),
                Some(ToggleProperties)
            );
        }
        assert_eq!(defaults.resolve(Context::Inspector, Char('z').into()), None);
        let mut prefs = BrowserPreferences::default();
        remap(&mut prefs, "properties", "toggle_group", "F1");
        remap(&mut prefs, "properties", "toggle_groups", "F2");
        let map = Keymap::new(&prefs)?;
        assert_eq!(map.resolve(Context::Inspector, Tab.into()), None);
        assert_eq!(map.resolve(Context::Inspector, BackTab.into()), None);
        for (number, action) in [(1, ToggleGroup), (2, ToggleGroups)] {
            let key = KeyCode::F(number).into();
            assert_eq!(map.resolve(Context::Inspector, key), Some(action));
            assert_eq!(map.resolve(Context::Properties, key), None);
        }
        Ok(())
    }

    #[test]
    fn resolves_modifiers_and_independent_overrides() -> Result<(), BindingError> {
        let mut prefs = BrowserPreferences::default();
        remap(&mut prefs, "focus", "explorer", "Ctrl+Left");
        remap(&mut prefs, "source", "next", "x");
        remap(&mut prefs, "outline", "parent", "x");
        let map = Keymap::new(&prefs)?;
        let press = |c| KeyEvent::new(Char(c), KeyModifiers::NONE);
        assert_eq!(map.resolve(Context::Outline, press('x')), Some(Parent));
        assert_eq!(map.resolve(Context::Source, press('x')), Some(Next));
        assert_eq!(map.resolve(Context::Outline, press('j')), Some(Next));
        assert_eq!(
            map.resolve(
                Context::Outline,
                KeyEvent::new(Char('j'), KeyModifiers::CONTROL)
            ),
            Some(FocusSource)
        );
        assert_eq!(
            map.resolve(
                Context::Source,
                KeyEvent::new(Char('h'), KeyModifiers::CONTROL)
            ),
            None
        );
        assert_eq!(map.keys(Context::Source, FocusExplorer), "Ctrl+Left");
        assert_eq!(
            map.resolve(Context::Editor, KeyEvent::new(BackTab, KeyModifiers::SHIFT)),
            Some(SwitchFocus)
        );
        Ok(())
    }

    #[test]
    fn control_aliases_share_bindings_and_conflicts_with_terminal_keys() -> Result<(), BindingError>
    {
        for (alias, action) in [("Ctrl+i", "outline.toggle_properties"), ("Ctrl+m", "save")] {
            let mut prefs = BrowserPreferences::default();
            remap(&mut prefs, "focus", "source", alias);
            let error = Keymap::new(&prefs)
                .err()
                .expect("overlapping actions")
                .to_string();
            for expected in [alias, "focus.source", action] {
                assert!(error.contains(expected), "{error}");
            }
        }
        let mut prefs = BrowserPreferences::default();
        remap(&mut prefs, "source", "toggle_properties", "v");
        remap(&mut prefs, "source", "next", "Ctrl+i");
        let map = Keymap::new(&prefs)?;
        for event in [
            KeyEvent::from(Tab),
            KeyEvent::new(Char('i'), KeyModifiers::CONTROL),
        ] {
            assert_eq!(map.resolve(Context::Source, event), Some(Next));
        }
        Ok(())
    }

    #[test]
    fn sibling_movement_bindings_are_independent_of_navigation() -> Result<(), BindingError> {
        let mut prefs = BrowserPreferences::default();
        remap(&mut prefs, "outline", "move_sibling_down", "F2");
        let keys = Keymap::new(&prefs)?;
        assert_eq!(
            keys.resolve(Context::Outline, KeyEvent::from(KeyCode::F(2))),
            Some(MoveSiblingDown)
        );
        assert_eq!(
            keys.resolve(Context::Outline, KeyEvent::from(Char(']'))),
            Some(NextSibling)
        );
        assert_eq!(
            keys.resolve(
                Context::Outline,
                KeyEvent::new(Char('j'), KeyModifiers::ALT)
            ),
            None
        );
        assert_eq!(
            keys.resolve(Context::Source, KeyEvent::from(KeyCode::F(2))),
            None
        );
        Ok(())
    }

    #[test]
    fn matches_uppercase_unicode_with_or_without_shift() -> Result<(), BindingError> {
        let mut prefs = BrowserPreferences::default();
        for letter in ['É', 'ῼ'] {
            remap(&mut prefs, "source", "next", &letter.to_string());
            let map = Keymap::new(&prefs)?;
            for modifiers in [KeyModifiers::NONE, KeyModifiers::SHIFT] {
                assert_eq!(
                    map.resolve(Context::Source, KeyEvent::new(Char(letter), modifiers)),
                    Some(Next)
                );
            }
            assert_eq!(
                map.resolve(Context::Source, KeyEvent::from(Char('é'))),
                None
            );
        }
        Ok(())
    }

    #[test]
    fn shifted_punctuation_uses_the_printed_character_unless_explicitly_bound()
    -> Result<(), BindingError> {
        let mut prefs = BrowserPreferences::default();
        remap(&mut prefs, "navigation", "toggle_hints", "F2");
        remap(&mut prefs, "source", "next", "?");
        let map = Keymap::new(&prefs)?;
        for modifiers in [KeyModifiers::NONE, KeyModifiers::SHIFT] {
            assert_eq!(
                map.resolve(Context::Source, KeyEvent::new(Char('?'), modifiers)),
                Some(Next)
            );
        }
        remap(&mut prefs, "source", "previous", "Shift+?");
        let map = Keymap::new(&prefs)?;
        assert_eq!(
            map.resolve(
                Context::Source,
                KeyEvent::new(Char('?'), KeyModifiers::SHIFT)
            ),
            Some(Previous)
        );
        assert_eq!(
            map.resolve(Context::Source, KeyEvent::from(Char('?'))),
            Some(Next)
        );
        Ok(())
    }

    #[test]
    fn validates_effective_context_after_all_overrides() {
        let mut prefs = BrowserPreferences::default();
        remap(&mut prefs, "focus", "source", "Ctrl+H");
        let message = Keymap::new(&prefs).err().expect("conflict").to_string();
        for value in ["Ctrl+h", "focus.source", "focus.explorer"] {
            assert!(message.contains(value))
        }
        remap(&mut prefs, "focus", "explorer", "Ctrl+J");
        assert!(Keymap::new(&prefs).is_ok());
        remap(&mut prefs, "focus", "explorer", "Enter");
        assert!(Keymap::new(&prefs).is_err());
        remap(&mut prefs, "focus", "explorer", "Shift+Tab");
        assert!(Keymap::new(&prefs).is_err());
    }
}
