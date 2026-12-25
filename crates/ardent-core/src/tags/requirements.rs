use std::fmt;

use indexmap::IndexMap;
use thiserror::Error;

use super::{
    AssignmentError, MemberDefinition, PropertyDefinition, PrototypeEdges, TagDefinitions,
    builtins, local,
};

/// A failed read, with property names ordered from the immediate input to the original failure.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub struct DependencyError {
    pub cause: String,
    pub path: Vec<String>,
}

impl DependencyError {
    pub fn via(&self) -> String {
        format!("via {}", self.path.join(" → "))
    }
}

impl fmt::Display for DependencyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Keep the property names with the cause, ahead of any source excerpt.
        let end = self.cause.find(['\r', '\n']).unwrap_or(self.cause.len());
        let (headline, details) = self.cause.split_at(end);
        write!(f, "{headline} ({}){details}", self.via())
    }
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum RequiredValueError {
    #[error("required value is missing")]
    Missing,
    /// Evaluation reached an operation that needs an absent input from this property.
    #[error("formula needs a value for this property")]
    MissingInput,
    /// The executed branch needs a node fact that a tag cannot supply.
    #[error("{0}")]
    MissingNodeInput(String),
    /// Retry after the named calculation on the current receiver completes.
    #[error("Pending property: {0}")]
    PendingProperty(String),
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Dependency(#[from] DependencyError),
    /// The entry exists even though its typed value cannot be read.
    #[error("{0}")]
    InvalidStored(String),
}

impl RequiredValueError {
    pub fn through(&self, property: &str) -> DependencyError {
        let mut path = vec![local::display(property).into_owned()];
        let cause = match self {
            Self::Dependency(error) => {
                path.extend_from_slice(&error.path);
                error.cause.clone()
            }
            other => other.to_string(),
        };
        DependencyError { cause, path }
    }
}

impl TagDefinitions {
    /// Only the project contribution is editable. Format providers keep their own requirements.
    pub fn local_requirements(&self, owner: &str) -> Vec<String> {
        let mut keys = self.requirements_in("tag-definitions", owner).to_vec();
        for key in self.requirements_in("tag-extensions", owner) {
            if !keys.contains(key) {
                keys.push(key.clone());
            }
        }
        keys
    }

    pub fn project_requirements(&self) -> impl Iterator<Item = &str> {
        self.all_tag_fields()
            .flat_map(|(_, fields)| fields.requires.iter().map(String::as_str))
    }

    pub fn has_project_requirements(&self) -> bool {
        self.project_requirements().next().is_some()
    }

    pub fn requirements_in(&self, section: &str, owner: &str) -> &[String] {
        match section {
            "tag-definitions" => self
                .custom
                .get(owner)
                .map_or(&[], |tag| &tag.values.requires),
            "tag-extensions" => self
                .extensions
                .get(owner)
                .map_or(&[], |tag| &tag.values.requires),
            _ => &[],
        }
    }

    /// The prototype walk preserves declaration order and visits shared ancestors once.
    pub fn requirements(
        &self,
        base: &str,
        tags: &[String],
    ) -> Result<IndexMap<String, Vec<String>>, AssignmentError> {
        let mut result = IndexMap::new();
        let roots = Some(base)
            .filter(|id| self.contains_tag(id))
            .into_iter()
            .chain(tags.iter().map(String::as_str));
        for visit in self.prototype_routes(roots, PrototypeEdges::Required)? {
            let owner = visit.owner;
            let mut add = |key: &str| {
                visit.record(result.entry(key.to_owned()).or_default());
            };
            for key in builtins::requirements(owner) {
                add(key);
            }
            if let Some(format) = self.formats.get(owner) {
                for (name, member) in format.properties.iter() {
                    if matches!(member, MemberDefinition::Detailed { required: true, .. }) {
                        add(&format!("{owner}.{name}"));
                    }
                }
            }
            for section in ["tag-definitions", "tag-extensions"] {
                for key in self.requirements_in(section, owner) {
                    add(key);
                }
            }
        }
        Ok(result
            .into_iter()
            .map(|(key, sources)| {
                (
                    key,
                    sources
                        .into_iter()
                        .map(|source| source.owner.to_owned())
                        .collect(),
                )
            })
            .collect())
    }

    pub fn property_for(
        &self,
        base: &str,
        tags: &[String],
        key: &str,
    ) -> Option<PropertyDefinition> {
        let mut definition = self.property_definition(key)?;
        definition.required = self.requirements(base, tags).ok()?.contains_key(key);
        Some(definition)
    }

    /// Presentation fields have no independent creation slot.
    pub fn derived_property(&self, receiver: &str, tags: &[String], key: &str) -> bool {
        self.presentation_sources(receiver, tags)
            .is_ok_and(|sources| sources.contains(key))
    }

    pub(super) fn validate_requirements(&self) -> Result<(), String> {
        for (owner, fields) in self.all_tag_fields() {
            if fields.requires.is_empty() {
                continue;
            }
            if let Some(key) = fields.requires.iter().find(|key| {
                key.rsplit_once('.')
                    .is_none_or(|(owner, name)| owner.is_empty() || name.is_empty())
            }) {
                return Err(format!(
                    "#{owner} requires a qualified property, found {key:?}"
                ));
            }
            let keys = match self.creation_property_keys(owner) {
                Ok(keys) => keys,
                Err(AssignmentError::UnavailableTag(_)) => continue,
                Err(_) if self.formats.is_empty() => continue,
                Err(error) => return Err(format!("#{owner}: {error}")),
            };
            for key in &fields.requires {
                if !keys.contains(key) {
                    return Err(format!("#{owner} requires unavailable property {key}"));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::RequiredValueError;
    use crate::config::Config;
    use std::error::Error;

    #[test]
    fn dependent_diagnostics_keep_the_path_above_the_source_excerpt() {
        let cause = "expected a number\r\n  value: bad\n         ^";
        let first = RequiredValueError::Invalid(cause.into()).through("self:4k2m9qx7tb.count");
        let failure = RequiredValueError::from(first).through("task.total");
        assert_eq!(failure.cause, cause);
        assert_eq!(failure.path, ["task.total", "self.count"]);
        assert_eq!(
            failure.to_string(),
            "expected a number (via task.total → self.count)\r\n  value: bad\n         ^"
        );
    }

    const RULES: &str = r#"schema: 1
tag-definitions:
  task:
    properties: {date: string, count: integer, active: boolean}
  task.recurring: {base: task, requires: [task.date, task.active, task.count]}
  reminder: {base: task, requires: [task.date]}
  daily: {tags: [task.recurring, reminder, task], properties: {date: string}}
"#;

    #[test]
    fn only_a_recurring_task_needs_a_due_date() -> Result<(), Box<dyn Error>> {
        use crate::properties::DeclarationField::{PropertyFormula, TagRequires};
        let yaml = "schema: 1\ntag-definitions:\n  task.task: {properties: {due: string}}\n  task.recurring: {base: task.task}\n";
        let mut defs = Config::from_yaml(yaml)?.tag_definitions;
        let change = |defs: &mut super::TagDefinitions, value: &str| {
            defs.set_declaration_field("tag-definitions", "task.recurring", TagRequires, value)
        };
        change(&mut defs, "task.task.due, task.task.due")?;
        assert_eq!(defs.local_requirements("task.recurring"), ["task.task.due"]);
        assert!(
            !defs
                .property_for("task.task", &[], "task.task.due")
                .ok_or("due")?
                .required
        );
        assert!(
            defs.property_for("task.task", &["task.recurring".into()], "task.task.due")
                .ok_or("due")?
                .required
        );
        assert!(change(&mut defs, "other.due").is_err());
        assert_eq!(defs.local_requirements("task.recurring"), ["task.task.due"]);
        assert!(
            defs.set_declaration_field(
                "tag-extensions",
                "system.tag.requires",
                PropertyFormula,
                "replace(this)"
            )
            .is_err()
        );
        change(&mut defs, "")?;
        assert!(
            !defs
                .property_for("task.recurring", &[], "task.task.due")
                .ok_or("due")?
                .required
        );
        Ok(())
    }

    #[test]
    fn legacy_requirements_keep_independent_owners() -> Result<(), Box<dyn Error>> {
        use crate::{view::ViewFile, yaml};
        let input = r#"schema: 1
entries:
  - anchor: {path: notes.md, fingerprint: '0000000000000000', status: confirmed}
    properties: {rank: {type: integer, required: true}}
    fields: {'self.rank': 0}
"#;
        let view = ViewFile::from_yaml(input)?;
        let saved = yaml::to_string(&view)?;
        assert!(!saved.contains("required:"));
        assert_eq!(view.entries[0].requires, ["self.rank"]);
        assert_eq!(ViewFile::from_yaml(&saved)?, view);
        assert!(ViewFile::from_yaml(&saved.replace("self.rank", "issue.rank")).is_err());
        let schema = "schema: 1\ntag-definitions:\n  issue: {properties: {rank: {type: integer, required: true}}, requires: [issue.rank]}\ntag-extensions:\n  issue: {properties: {points: {type: integer, required: true}}}\n";
        let defs = Config::from_yaml(schema)?.tag_definitions;
        let required = defs.requirements("issue", &[])?;
        assert_eq!(required["issue.rank"], ["issue"]);
        assert_eq!(required["issue.points"], ["issue"]);
        assert!(!required.contains_key("self.rank"));
        Ok(())
    }

    #[test]
    fn union_preserves_contributors_and_identity() -> Result<(), Box<dyn Error>> {
        let mut defs = Config::from_yaml(RULES)?.tag_definitions;
        let required = defs.requirements("daily", &[])?;
        assert_eq!(required["task.date"], ["task.recurring", "reminder"]);
        assert!(!required.contains_key("daily.date"));
        assert!(!defs.requirements("task", &[])?.contains_key("task.date"));
        for (key, value) in [("task.count", "0"), ("task.active", "false")] {
            assert!(
                defs.property_for("daily", &[], key)
                    .and_then(|d| d.parse(value))
                    .is_some()
            );
        }
        assert!(
            defs.property_for("daily", &[], "task.date")
                .and_then(|d| d.parse(""))
                .is_some()
        );
        let key = "system.tag.requires";
        let definition = defs.property_definition(key).ok_or("missing requires")?;
        assert_eq!(defs.formula(&definition), Some("union(this)"));
        assert!(defs.clear_property_formula(key).is_err());
        assert!(defs.restore_property_formula(key).is_err());
        for invalid in ["daily.date", "date", "unknown.date"] {
            assert!(Config::from_yaml(&RULES.replace("task.date", invalid)).is_err());
        }
        Ok(())
    }
}
