use super::{AssignmentError, MemberDefinition, PropertyDefinition, TagDefinitions, builtins};
use cel::common::ast::{Expr, LiteralValue, operators};
use indexmap::IndexMap;

fn always_absent(expr: &Expr) -> bool {
    match expr {
        Expr::Literal(LiteralValue::Null) => true,
        Expr::Call(call) if call.func_name == operators::CONDITIONAL => {
            matches!(call.args.as_slice(), [_, yes, no] if always_absent(&yes.expr) && always_absent(&no.expr))
        }
        _ => false,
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
        let mut result = IndexMap::<String, Vec<String>>::new();
        let roots = Some(base)
            .filter(|id| self.contains_tag(id))
            .into_iter()
            .chain(tags.iter().map(String::as_str));
        self.visit_prototypes(roots, |owner| {
            let mut add = |key: &str| {
                let sources = result.entry(key.to_owned()).or_default();
                if sources.last().is_none_or(|last| last != owner) {
                    sources.push(owner.into());
                }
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
        })?;
        Ok(result)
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

    pub fn required_on_entry(
        &self,
        base: Option<&str>,
        entry: &crate::view::ViewEntry,
        key: &str,
    ) -> bool {
        let tags = match entry.fields.get("tags") {
            Some(crate::view::FieldValue::Texts(tags)) => tags.as_slice(),
            _ => &[],
        };
        entry.requires.iter().any(|k| k == key)
            || self
                .requirements(base.unwrap_or_default(), tags)
                .is_ok_and(|set| set.contains_key(key))
    }

    /// Calculated results have no independent creation slot unless their formula reads local input.
    pub fn derived_property(&self, receiver: &str, key: &str) -> bool {
        self.computed_member(key)
            || self.tag_expression(receiver, key).is_some()
            || self
                .property_definition(key)
                .as_ref()
                .and_then(|d| self.custom_formula(d))
                .is_some_and(|text| {
                    !super::Program::compile(text)
                        .is_ok_and(|program| program.references().has_variable("this"))
                })
    }

    /// Check all possible reads, even those skipped by the current input values.
    pub fn check_required_formulas(
        &self,
        mut reads: impl FnMut(&str, &super::PropertyExpression) -> Result<Vec<String>, String>,
    ) -> Result<(), String> {
        for receiver in self.tag_names() {
            let Ok(required) = self.requirements(receiver, &[]) else {
                continue;
            };
            let sources = self
                .presentation_sources(receiver, &[])
                .map_err(|e| e.to_string())?;
            let mut checked = std::collections::BTreeSet::new();
            for key in required.keys() {
                let mut pending = vec![(key.clone(), false)];
                let mut path = Vec::new();
                while let Some((key, done)) = pending.pop() {
                    if done {
                        checked.insert(key);
                        path.pop();
                        continue;
                    }
                    if checked.contains(&key) {
                        continue;
                    }
                    let cycle = path.contains(&key);
                    path.push(key.clone());
                    let diagnostic =
                        |reason: &str| format!("#{receiver}: {}: {reason}", path.join(" → "));
                    if cycle {
                        return Err(diagnostic("cyclic required formula"));
                    }
                    if !required.contains_key(&key) {
                        return Err(diagnostic("property is not required"));
                    }
                    pending.push((key.clone(), true));
                    let definition = self.property_definition(&key);
                    let supplied = self.tag_property_value(receiver, &key);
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
                            return Err(diagnostic("required formula always returns null"));
                        }
                        let owner = scope
                            .or_else(|| key.rsplit_once('.').map(|(owner, _)| owner))
                            .unwrap_or(receiver);
                        let dependencies =
                            reads(owner, &expression).map_err(|reason| diagnostic(&reason))?;
                        pending.extend(dependencies.into_iter().rev().map(|name| (name, false)));
                    }
                }
            }
        }
        Ok(())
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
            let Ok(keys) = self.creation_property_keys(owner) else {
                // A project can refer to a format before its package has loaded.
                continue;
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
