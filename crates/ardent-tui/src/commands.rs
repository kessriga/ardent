//! Inspect declared plugin commands without invoking their providers.

use std::collections::BTreeMap;
use std::io;

use ardent_core::outline::Outline;
use ardent_core::tags::TagDefinitions;
use crossterm::event::{KeyCode, KeyEvent};

use crate::keymap::{Action, Context};
use crate::{Browser, Document, Screen, TAG_CATALOG, tag_outline};

/// Virtual document identifier for the read-only Commands outline.
pub const COMMAND_CATALOG: &str = "\0commands";

/// An installed plugin's command and its current availability for display.
pub struct CommandEntry {
    pub plugin: String,
    pub id: String,
    pub unavailable: Option<String>,
}

impl Document {
    /// Build a package-grouped outline. Its command rows inspect the supplied tag declarations.
    pub fn command_catalog(definitions: TagDefinitions, commands: Vec<CommandEntry>) -> Self {
        let mut providers = BTreeMap::<String, Vec<CommandEntry>>::new();
        for entry in commands {
            providers
                .entry(entry.plugin.clone())
                .or_default()
                .push(entry);
        }
        let mut outline = Outline::build("ardent", "Commands", &[], &[]);
        outline.nodes[0].fingerprint = COMMAND_CATALOG.into();
        for (plugin, mut entries) in providers {
            let group = format!("Commands#{plugin}");
            outline
                .nodes
                .push(tag_outline::row(group.clone(), plugin, "group"));
            entries.sort_by(|a, b| a.id.cmp(&b.id));
            for entry in entries {
                let mut label = definitions.declaration_label(&entry.id);
                if let Some(reason) = entry.unavailable {
                    label.push_str(&format!(" ({reason})"));
                }
                outline.nodes.push(tag_outline::row(
                    format!("{group}/{}", entry.id),
                    label,
                    "tag",
                ));
            }
        }
        Self {
            tag_definitions: definitions,
            ..Self::read_only(outline, Vec::new())
        }
    }

    pub(super) fn is_declaration_catalog(&self) -> bool {
        self.outline.nodes.first().is_some_and(|node| {
            node.type_tag == "ardent.file"
                && matches!(node.fingerprint.as_str(), TAG_CATALOG | COMMAND_CATALOG)
        })
    }
}

impl Browser {
    pub(super) fn handle_command_key(
        &mut self,
        key: KeyEvent,
        context: Context,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) -> bool {
        if self.reading_tag_choices()
            || matches!(self.screen(), Some(Screen::Outline(page)) if page.tag_input.is_some())
        {
            return false;
        }
        let commands = self.open_path() == Some(COMMAND_CATALOG);
        let action = self.keymap.resolve(context, key);
        if matches!(context, Context::Outline | Context::Explorer)
            && ((action == Some(Action::BrowseCommands) && !self.is_single_file())
                || (commands && matches!(key.code, KeyCode::Esc | KeyCode::Char('q'))))
        {
            match self.toggle_catalog(COMMAND_CATALOG, load) {
                Ok(()) => self.pending_catalog = None,
                Err(error) => self.closed_draft_message = Some(error.to_string()),
            }
            return true;
        }
        commands
            && matches!(
                action,
                Some(
                    Action::Edit
                        | Action::AddProperty
                        | Action::AppendListItem
                        | Action::DeleteProperty
                        | Action::UnsetValue
                        | Action::RestoreValue
                        | Action::CreateChild
                        | Action::Delete
                        | Action::MoveSiblingDown
                        | Action::MoveSiblingUp
                        | Action::AskAgent
                        | Action::ComposeAgent
                        | Action::AssignTag
                        | Action::ShowActions
                        | Action::SemanticRename
                        | Action::FocusSource
                )
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Focus, render, tests};

    #[test]
    fn inspect_offline_command_and_restore_each_origin() -> io::Result<()> {
        let load = |path: &str| {
            if path != COMMAND_CATALOG {
                return tests::editing_document("tomorrow");
            }
            let definitions = ardent_core::config::Config::from_yaml(
                "schema: 1\ntag-definitions:\n  lsp.rename: {base: system.command}\n  rust.rename: {base: lsp.rename}\n",
            ).map_err(io::Error::other)?.tag_definitions;
            Ok(Document::command_catalog(
                definitions,
                vec![CommandEntry {
                    plugin: "Rust".into(),
                    id: "rust.rename".into(),
                    unavailable: Some("server offline".into()),
                }],
            ))
        };
        let mut browser = Browser::new(tests::files(None));
        browser.enter(&load);
        for focus in [Focus::Explorer, Focus::Outline] {
            browser.set_focus(focus);
            browser.key(KeyCode::Char('C'), 25, false, &load);
            assert_eq!(browser.open_path(), Some(COMMAND_CATALOG));
            let Some(Screen::Outline(page)) = browser.opened.as_mut().map(|file| &mut file.screen)
            else {
                return Err(io::Error::other("Commands did not open"));
            };
            assert!(
                page.tree
                    .reveal(&page.document.outline, "Commands#Rust/rust.rename")
            );
            let screen = |b: &Browser| render::snapshot(b, 120, 35).0.join("\n");
            let catalog = screen(&browser);
            assert!(
                catalog.contains("└─  >rust.rename (server offline)"),
                "{catalog}"
            );
            for key in ['e', 'o', 'd', 'r', 'A'] {
                browser.key(KeyCode::Char(key), 25, false, &load);
            }
            browser.key(KeyCode::Enter, 25, false, &load);
            assert!(browser.dialog.is_none());
            browser.key(KeyCode::Char('p'), 25, false, &load);
            let inspected = screen(&browser);
            assert!(inspected.contains(">rust.rename properties"), "{inspected}");
            assert!(inspected.contains(">lsp.rename"), "{inspected}");
            assert!(
                !inspected.contains("│>rust.rename (server offline)"),
                "{inspected}"
            );
            browser.key(KeyCode::Esc, 25, false, &load);
            browser.key(KeyCode::Esc, 25, false, &load);
            assert_eq!(browser.focus, focus);
            assert_eq!(browser.open_path(), Some("notes.md"));
        }
        Ok(())
    }
}
