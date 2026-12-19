use super::{
    AssignmentError, MemberDefinition, PropertyDefinition, PrototypeEdges, TagDefinitions, builtins,
};
use crate::view::ViewEntry;
use cel::common::ast::{Expr, LiteralValue, operators};
use cel::common::types::CelBool;
use indexmap::IndexMap;
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum RequiredValueError {
    #[error("required value is missing")]
    Missing,
    #[error("{0}")]
    Invalid(String),
}

#[derive(Debug, Error)]
pub enum RequirementError {
    #[error("#{receiver}: {source}")]
    Resolution {
        receiver: String,
        source: AssignmentError,
    },
    #[error("#{receiver}: {}: {cause}", path.join(" → "))]
    Dependency {
        receiver: String,
        path: Vec<String>,
        cause: DependencyError,
    },
}

#[derive(Debug, Error)]
pub enum DependencyError {
    #[error("cyclic required formula")]
    Cycle,
    #[error("property is not required")]
    Optional,
    #[error("required formula always returns null")]
    Absent,
    #[error("{0}")]
    Expression(String),
}

fn always_absent(expr: &Expr) -> bool {
    match expr {
        Expr::Literal(LiteralValue::Null) => true,
        Expr::Call(call) if call.func_name == operators::CONDITIONAL => {
            let [condition, yes, no] = call.args.as_slice() else {
                return false;
            };
            match &condition.expr {
                Expr::Literal(LiteralValue::Boolean(value)) => {
                    always_absent(if *value == CelBool::TRUE {
                        &yes.expr
                    } else {
                        &no.expr
                    })
                }
                _ => always_absent(&yes.expr) && always_absent(&no.expr),
            }
        }
        _ => false,
    }
}

fn local_value(expr: &Expr) -> bool {
    matches!(expr, Expr::Select(select) if !select.test
        && select.field == "value"
        && matches!(&select.operand.expr, Expr::Ident(id) if id == "this"))
}

// Evaluate only conditions whose outcome is known when the local input is null.
fn missing_branch(condition: &Expr) -> Option<bool> {
    match condition {
        Expr::Literal(LiteralValue::Boolean(value)) => Some(*value == CelBool::TRUE),
        Expr::Call(call)
            if matches!(
                call.func_name.as_str(),
                operators::EQUALS | operators::NOT_EQUALS
            ) =>
        {
            let [a, b] = call.args.as_slice() else {
                return None;
            };
            let literal = match (&a.expr, &b.expr) {
                (input, Expr::Literal(value)) | (Expr::Literal(value), input)
                    if local_value(input) =>
                {
                    value
                }
                _ => return None,
            };
            Some(matches!(literal, LiteralValue::Null) == (call.func_name == operators::EQUALS))
        }
        _ => None,
    }
}

fn needs_operand(expr: &Expr) -> bool {
    match expr {
        Expr::Select(_) => local_value(expr),
        Expr::Call(call) if call.func_name == operators::CONDITIONAL => {
            let [condition, yes, no] = call.args.as_slice() else {
                return false;
            };
            needs_operand(&condition.expr)
                || match missing_branch(&condition.expr) {
                    Some(true) => needs_operand(&yes.expr),
                    Some(false) => needs_operand(&no.expr),
                    None => needs_operand(&yes.expr) && needs_operand(&no.expr),
                }
        }
        Expr::Call(call)
            if matches!(
                call.func_name.as_str(),
                operators::ADD
                    | operators::SUBSTRACT
                    | operators::MULTIPLY
                    | operators::DIVIDE
                    | operators::MODULO
                    | operators::NEGATE
                    | operators::LOGICAL_NOT
                    | operators::LESS
                    | operators::LESS_EQUALS
                    | operators::GREATER
                    | operators::GREATER_EQUALS
                    | operators::INDEX
                    | "int"
                    | "uint"
                    | "double"
                    | "string"
                    | "bool"
                    | "size"
            ) =>
        {
            call.target.iter().any(|arg| needs_operand(&arg.expr))
                || call.args.iter().any(|arg| needs_operand(&arg.expr))
        }
        _ => false,
    }
}

impl TagDefinitions {
    /// A writable formula can supply a value without local input unless it needs that operand.
    pub fn can_calculate_without_input(&self, def: &PropertyDefinition) -> bool {
        self.custom_formula(def).is_some_and(|text| {
            !super::Program::compile(text)
                .is_ok_and(|program| needs_operand(&program.expression().expr))
        })
    }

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

    pub fn has_requirement(&self, key: &str) -> bool {
        self.project_requirements().any(|k| k == key)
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

    pub fn required_on_entry(&self, base: Option<&str>, entry: &ViewEntry, key: &str) -> bool {
        let tags = entry.assigned_tags();
        entry.requires.iter().any(|k| k == key)
            || self
                .requirements(base.unwrap_or_default(), tags)
                .is_ok_and(|set| set.contains_key(key))
    }

    /// Calculated results have no independent creation slot unless their formula reads local input.
    pub fn derived_property(&self, receiver: &str, tags: &[String], key: &str) -> bool {
        self.presentation_sources(receiver, tags)
            .is_ok_and(|sources| sources.contains(key))
            || self
                .property_definition(key)
                .as_ref()
                .and_then(|d| self.custom_formula(d))
                .is_some_and(|text| {
                    !super::Program::compile(text)
                        .is_ok_and(|program| program.references().has_variable("this"))
                })
    }

    /// Check all possible reads, including inactive branches. A calculated input must wait
    /// until values at lower dependency depths have been supplied.
    pub fn check_required_formulas(
        &self,
        base: &str,
        tags: &[String],
        entry: Option<&ViewEntry>,
        mut reads: impl FnMut(&str, &super::PropertyExpression) -> Result<Vec<String>, String>,
    ) -> Result<BTreeMap<String, usize>, RequirementError> {
        let receiver = std::iter::once(base)
            .chain(tags.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" + #");
        let resolution = |source| RequirementError::Resolution {
            receiver: receiver.clone(),
            source,
        };
        let mut required = self.requirements(base, tags).map_err(resolution)?;
        if let Some(entry) = entry {
            for key in &entry.requires {
                required.entry(key.clone()).or_default();
            }
        }
        let sources = self.presentation_sources(base, tags).map_err(resolution)?;
        let mut depths = BTreeMap::new();
        for key in required.keys() {
            let mut pending = vec![(key.clone(), None::<Vec<String>>)];
            let mut path = Vec::new();
            while let Some((key, dependencies)) = pending.pop() {
                if let Some(inputs) = dependencies {
                    let depth = inputs
                        .iter()
                        .filter_map(|input| depths.get(input))
                        .max()
                        .copied()
                        .unwrap_or(0);
                    depths.insert(key, depth + 1);
                    path.pop();
                    continue;
                }
                if depths.contains_key(&key) {
                    continue;
                }
                let cycle = path.contains(&key);
                path.push(key.clone());
                let diagnostic = |cause| RequirementError::Dependency {
                    receiver: receiver.clone(),
                    path: path.clone(),
                    cause,
                };
                if cycle {
                    return Err(diagnostic(DependencyError::Cycle));
                }
                if !required.contains_key(&key) {
                    return Err(diagnostic(DependencyError::Optional));
                }
                let definition = match entry {
                    Some(entry) => self.entry_property_definition(entry, &key),
                    None => self.property_definition(&key),
                };
                let supplied = self.prototype_value(base, tags, &key);
                let formula = sources.for_field(&key, supplied.as_deref()).or_else(|| {
                    let text = self.custom_formula(definition.as_ref()?)?;
                    Some((super::PropertyExpression::Formula(text.into()), None))
                });
                if let Some((expression, scope)) = formula {
                    if let super::PropertyExpression::Formula(text) = &expression
                        && text.contains("null")
                        && super::Program::compile(text)
                            .is_ok_and(|program| always_absent(&program.expression().expr))
                    {
                        return Err(diagnostic(DependencyError::Absent));
                    }
                    let owner = scope
                        .or_else(|| key.rsplit_once('.').map(|(owner, _)| owner))
                        .unwrap_or(base);
                    let dependencies = reads(owner, &expression)
                        .map_err(|reason| diagnostic(DependencyError::Expression(reason)))?;
                    pending.push((key, Some(dependencies.clone())));
                    pending.extend(dependencies.into_iter().rev().map(|name| (name, None)));
                } else {
                    depths.insert(key, 0);
                    path.pop();
                }
            }
        }
        Ok(depths)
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
    use crate::config::Config;
    use std::error::Error;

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
    fields: {'@self.rank': 0}
"#;
        let view = ViewFile::from_yaml(input)?;
        let saved = yaml::to_string(&view)?;
        assert!(!saved.contains("required:"));
        assert_eq!(view.entries[0].requires, ["@self.rank"]);
        assert_eq!(ViewFile::from_yaml(&saved)?, view);
        assert!(ViewFile::from_yaml(&saved.replace("@self.rank", "issue.rank")).is_err());
        let schema = "schema: 1\ntag-definitions:\n  issue: {properties: {rank: {type: integer, required: true}}, requires: [issue.rank]}\ntag-extensions:\n  issue: {properties: {points: {type: integer, required: true}}}\n";
        let defs = Config::from_yaml(schema)?.tag_definitions;
        let required = defs.requirements("issue", &[])?;
        assert_eq!(required["issue.rank"], ["issue"]);
        assert_eq!(required["issue.points"], ["issue"]);
        assert!(!required.contains_key("@self.rank"));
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
                .is_none()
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
