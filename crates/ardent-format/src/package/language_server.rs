use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use ardent_core::actions::ActionParameter;
use ardent_core::tags::{DeclarationValue, FormatTag, Members};
use ardent_core::yaml;
use serde::Deserialize;

use super::Manifest;
use crate::runtime::{self, RuntimeError};

/// The trusted release default, independent of any project-selected Rust package.
pub fn bundled_rust_server() -> Option<String> {
    let Manifest::Format(manifest) =
        yaml::read(include_str!("../../../../plugins/rust/plugin.yaml"), 1).ok()?
    else {
        return None;
    };
    Some(manifest.language_server?.executable)
}

/// Optional capabilities of an installed format. The host chooses the executable from its bundled default or User Settings.
#[derive(Clone, Debug)]
pub struct LanguageServer {
    pub language: String,
    pub executable: String,
    pub commands: Vec<LanguageCommand>,
    pub workspace_files: Vec<String>,
}

/// A bundled verifier. Neither the manifest nor the project names a worker executable.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum MoveEngine {
    Rust,
}

/// A concrete package action with its inherited, offline protocol contract.
#[derive(Clone, Debug)]
pub struct LanguageCommand {
    pub id: String,
    pub prototype: String,
    pub title: String,
    pub target: String,
    pub parameters: Vec<ActionParameter>,
    pub owner_types: Vec<String>,
    pub parent_types: Vec<String>,
    /// Fixed by the installed command so an edit cannot redefine an ordinary statement as an import.
    pub import_keyword: Option<String>,
    pub move_engine: Option<MoveEngine>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(super) struct Declaration {
    language: String,
    executable: String,
    commands: BTreeMap<String, CommandDeclaration>,
    #[serde(default)]
    workspace_files: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct CommandDeclaration {
    #[serde(rename = "base")]
    prototype: String,
    granted_by: Vec<String>,
    #[serde(default)]
    parent_types: Vec<String>,
    import_keyword: Option<String>,
    move_engine: Option<MoveEngine>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SharedCommand {
    call: String,
    title: String,
    description: String,
    target: String,
    #[serde(rename = "base")]
    type_tag: String,
    properties: Members,
    arguments: Members,
}

#[derive(Deserialize)]
struct Library {
    commands: BTreeMap<String, SharedCommand>,
}

pub(super) const LSP_COMMANDS: &str = include_str!("../../../../guests/shared/lsp-commands.yaml");

static LIBRARY: LazyLock<Result<Library, String>> =
    LazyLock::new(|| yaml::read(LSP_COMMANDS, 1).map_err(|error| error.to_string()));

impl Declaration {
    pub(super) fn has_commands(&self) -> bool {
        !self.commands.is_empty()
    }

    pub(super) fn resolve(self, package: &str, namespace: &str) -> Result<LanguageServer, String> {
        if !runtime::tag_segment(&self.language) || self.executable.trim().is_empty() {
            return Err("invalid language-server language or executable".into());
        }
        let library = LIBRARY.as_ref().map_err(Clone::clone)?;
        let mut commands = Vec::new();
        for (local, command) in self.commands {
            if !runtime::tag_segment(&local) || command.granted_by.is_empty() {
                return Err(format!(
                    "invalid language-server command {local:?} or missing grant"
                ));
            }
            let shared = library
                .commands
                .get(&command.prototype)
                .ok_or_else(|| format!("unknown LSP command prototype {:?}", command.prototype))?;
            // Older Rust packages cannot opt out by omitting the new capability.
            let move_engine = match (package, command.prototype.as_str(), command.move_engine) {
                ("rust", "lsp.move", _) => Some(MoveEngine::Rust),
                (_, _, None) => None,
                _ => return Err(format!("Unsupported Move engine for {package}.{local}")),
            };
            commands.push(LanguageCommand {
                move_engine,
                id: format!("{package}.{local}"),
                prototype: command.prototype,
                title: shared.title.clone(),
                target: shared.target.clone(),
                parameters: shared.arguments.action_parameters(),
                owner_types: qualified_types(namespace, command.granted_by)?,
                parent_types: qualified_types(namespace, command.parent_types)?,
                import_keyword: command.import_keyword,
            });
        }
        Ok(LanguageServer {
            language: self.language,
            executable: self.executable,
            commands,
            workspace_files: self.workspace_files,
        })
    }
}

fn qualified_types(namespace: &str, types: Vec<String>) -> Result<Vec<String>, String> {
    let mut qualified = BTreeSet::new();
    for ty in types {
        if !runtime::tag_segment(&ty) || !qualified.insert(format!("{namespace}.{ty}")) {
            return Err(format!("invalid or repeated command target type {ty:?}"));
        }
    }
    Ok(qualified.into_iter().collect())
}

impl LanguageCommand {
    /// Build the same command entity for an offline browser and the full format tag catalog.
    pub fn tag_declaration(&self) -> FormatTag {
        let mut fields = BTreeMap::new();
        for (name, types) in [
            ("system.action.granted-by".to_owned(), &self.owner_types),
            (
                format!("{}.parent-types", self.prototype),
                &self.parent_types,
            ),
        ] {
            if !types.is_empty() {
                fields.insert(
                    name,
                    DeclarationValue::List(
                        types.iter().cloned().map(DeclarationValue::Text).collect(),
                    ),
                );
            }
        }
        FormatTag {
            is_node: false,
            type_tag: Some(self.prototype.clone()),
            fields,
            description: Some(self.title.clone()),
            ..Default::default()
        }
    }
}

impl LanguageServer {
    /// The package host supplies these shared tags once for all command providers.
    pub fn is_shared_tag(id: &str) -> bool {
        LIBRARY
            .as_ref()
            .is_ok_and(|library| library.commands.contains_key(id))
    }

    pub(super) fn apply_grants(
        &self,
        tags: &mut BTreeMap<String, FormatTag>,
    ) -> Result<(), RuntimeError> {
        for command in &self.commands {
            for owner in &command.owner_types {
                let tag = tags.get_mut(owner).ok_or_else(|| {
                    RuntimeError::Failure(format!("unknown grant owner {owner} for {}", command.id))
                })?;
                tag.workspace_actions.push(command.id.clone());
                tag.commands
                    .insert(command.id.clone(), command.title.clone());
            }
            for parent in &command.parent_types {
                if !tags.contains_key(parent) {
                    return Err(RuntimeError::Failure(format!(
                        "unknown parent type {parent} for {}",
                        command.id
                    )));
                }
            }
            if tags
                .insert(command.id.clone(), command.tag_declaration())
                .is_some()
            {
                return Err(RuntimeError::Failure(format!(
                    "duplicate command tag {}",
                    command.id
                )));
            }
        }
        Ok(())
    }

    /// Include the shared declarations once alongside the plugin commands that inherit them.
    pub fn include_shared_tags(tags: &mut BTreeMap<String, FormatTag>) -> Result<(), String> {
        let library = LIBRARY.as_ref().map_err(Clone::clone)?;
        for (id, command) in &library.commands {
            if tags.values().any(|tag| {
                tag.type_tag.as_ref() == Some(id)
                    || tag.tags.iter().any(|prototype| prototype.id() == id)
            }) {
                let declaration = FormatTag {
                    format_plugin: Some("lsp".into()),
                    is_node: false,
                    type_tag: Some(command.type_tag.clone()),
                    properties: command.properties.clone(),
                    arguments: Some(command.arguments.clone()),
                    fields: BTreeMap::from([
                        (
                            format!("{id}.target"),
                            DeclarationValue::Text(command.target.clone()),
                        ),
                        (
                            "system.action.call".into(),
                            DeclarationValue::Text(command.call.clone()),
                        ),
                    ]),
                    description: Some(command.description.clone()),
                    ..Default::default()
                };
                if let Some(existing) = tags.insert(id.clone(), declaration.clone())
                    && existing != declaration
                {
                    return Err(format!(
                        "tag {id} conflicts with its shared LSP declaration"
                    ));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::tags::{ActionVerb, TagDefinitions};

    #[test]
    fn move_engine_is_mandatory_for_rust_and_reserved_to_its_move_command() -> Result<(), String> {
        let resolve = |package: &str, prototype: &str, move_engine| {
            Declaration {
                language: package.into(),
                executable: "server".into(),
                workspace_files: Vec::new(),
                commands: BTreeMap::from([(
                    "action".into(),
                    CommandDeclaration {
                        prototype: prototype.into(),
                        granted_by: vec!["item".into()],
                        parent_types: vec![],
                        import_keyword: None,
                        move_engine,
                    },
                )]),
            }
            .resolve(package, package)
        };
        let rust = Some(MoveEngine::Rust);
        for engine in [None, rust] {
            let server = resolve("rust", "lsp.move", engine)?;
            assert_eq!(server.commands[0].move_engine, rust);
        }
        let other = resolve("other", "lsp.move", None)?;
        assert_eq!(other.commands[0].move_engine, None);
        assert!(resolve("other", "lsp.move", rust).is_err());
        assert!(resolve("rust", "lsp.rename", rust).is_err());
        Ok(())
    }

    #[test]
    fn packages_sharing_a_protocol_command_keep_distinct_grants() -> Result<(), String> {
        let mut tags = BTreeMap::new();
        for package in ["one", "two"] {
            let server = Declaration {
                language: "rust".into(),
                executable: "rust-analyzer".into(),
                workspace_files: Vec::new(),
                commands: BTreeMap::from([(
                    "rename".into(),
                    CommandDeclaration {
                        prototype: "lsp.rename".into(),
                        granted_by: vec![package.into()],
                        parent_types: vec![],
                        import_keyword: None,
                        move_engine: None,
                    },
                )]),
            }
            .resolve(package, "shared")?;
            tags.insert(format!("shared.{package}"), FormatTag::default());
            server
                .apply_grants(&mut tags)
                .map_err(|error| error.to_string())?;
        }
        LanguageServer::include_shared_tags(&mut tags)?;
        let mut catalog = TagDefinitions::default();
        catalog.resolve_formats(tags, BTreeSet::new())?;
        for package in ["one", "two"] {
            let id = format!("{package}.rename");
            let grants = catalog
                .action_declarations(&format!("shared.{package}"), &[])
                .map_err(|error| error.to_string())?;
            assert_eq!(
                grants
                    .iter()
                    .filter(|g| g.verb == ActionVerb::Workspace)
                    .map(|g| &g.target)
                    .collect::<Vec<_>>(),
                [&id]
            );
            assert_eq!(
                catalog.tag_property_value(&id, "system.action.granted-by"),
                Some(format!(r#"["shared.{package}"]"#))
            );
            assert!(catalog.matches_tag(&id, &[], "system.action"));
            assert_eq!(
                catalog
                    .action_call(ActionVerb::Workspace, &id)
                    .map(|call| call.call()),
                Some("applyWorkspace(arguments)")
            );
            assert!(
                catalog
                    .commands(&format!("shared.{package}"), &[])
                    .keys()
                    .any(|key| key.as_str() == id)
            );
        }
        Ok(())
    }
}
