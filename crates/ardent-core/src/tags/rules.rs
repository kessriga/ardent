//! Local declarations retain their origin even when a project extends a plugin type.
use std::collections::{BTreeMap, BTreeSet};

use ardent_model::RuleScope;
use cel::Env;
use cel::common::ast::{Expr, LiteralValue, operators};
use serde::{Deserialize, Serialize};

use super::{ACTION, AssignmentError, DeclarationSource, PrototypeEdges, TagDefinitions, formula};
use crate::config::valid_property_name;

mod types;

#[derive(Clone, Debug, Eq, PartialEq, Hash, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub formula: String,
    #[serde(default)]
    pub message: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Hash, Deserialize, Serialize)]
pub struct RuleLists {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invariants: Vec<Rule>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub preconditions: BTreeMap<String, Vec<Rule>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedRule<'a> {
    pub owner: &'a str,
    pub action: Option<&'a str>,
    pub rule: &'a Rule,
    pub source: DeclarationSource,
}

impl ResolvedRule<'_> {
    pub fn id(&self) -> String {
        match self.action {
            None => format!("#{}.{}", self.owner, self.rule.name),
            Some(action) => format!("#{}.@{action}.{}", self.owner, self.rule.name),
        }
    }

    pub fn failure(&self, target: &str, cause: impl std::fmt::Display) -> String {
        format!("{target}: {}: {} ({cause})", self.id(), self.rule.message)
    }
}

#[derive(Deserialize, Serialize)]
struct Draft {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    action: Option<String>,
    #[serde(flatten)]
    rule: Rule,
}

impl RuleLists {
    pub(super) fn draft(&self) -> Result<String, serde_json::Error> {
        let items = self
            .iter("", DeclarationSource::Project)
            .map(|r| {
                serde_json::to_string(&Draft {
                    action: r.action.map(String::from),
                    rule: r.rule.clone(),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        serde_json::to_string(&items)
    }

    pub(super) fn from_draft(text: &str) -> Result<Self, String> {
        let mut lists = Self::default();
        for item in serde_json::from_str::<Vec<String>>(text).map_err(|e| e.to_string())? {
            let Draft { action, rule } = serde_json::from_str(&item)
                .map_err(|e| format!("Expected a rule with name, formula and message: {e}"))?;
            match action {
                None => lists.invariants.push(rule),
                Some(id) => lists.preconditions.entry(id).or_default().push(rule),
            }
        }
        Ok(lists)
    }

    fn iter<'a>(
        &'a self,
        owner: &'a str,
        source: DeclarationSource,
    ) -> impl Iterator<Item = ResolvedRule<'a>> {
        self.invariants
            .iter()
            .map(|rule| (None, rule))
            .chain(
                self.preconditions.iter().flat_map(|(id, rules)| {
                    rules.iter().map(move |rule| (Some(id.as_str()), rule))
                }),
            )
            .map(move |(action, rule)| ResolvedRule {
                owner,
                action,
                rule,
                source,
            })
    }

    pub fn validate(&self, owner: &str) -> Result<(), String> {
        let mut names = BTreeSet::new();
        for entry in self.iter(owner, DeclarationSource::Project) {
            let rule = entry.rule;
            if !valid_property_name(&rule.name) || !names.insert((entry.action, &rule.name)) {
                return Err(format!("{}: invalid or duplicate rule name", entry.id()));
            }
            if rule.message.trim().is_empty() {
                return Err(format!("{}: missing rule message", entry.id()));
            }
            if rule.formula.len() > 16 * 1024 {
                return Err(entry.failure(owner, "formula exceeds 16 KiB"));
            }
            let expr = Env::default()
                .parser()
                .parse(&rule.formula)
                .map_err(|e| entry.failure(owner, e))?;
            if !can_return_boolean(&expr.expr, entry.action) {
                return Err(entry.failure(owner, "expected a Boolean"));
            }
            let program = formula::compile(&rule.formula).map_err(|e| entry.failure(owner, e))?;
            if entry.action.is_none()
                && ["arguments", "today", "now"]
                    .iter()
                    .any(|key| program.references().has_variable(key))
            {
                return Err(entry.failure(owner, "invariants cannot read arguments or time"));
            }
        }
        Ok(())
    }
}

fn node_expression(expr: &Expr) -> bool {
    let list = match expr {
        Expr::Ident(id) => return matches!(id.trim_start_matches('.'), "node" | "entity"),
        Expr::Call(call) if call.func_name == operators::INDEX => call.args.first(),
        Expr::Call(call) if call.func_name == "only" => call.target.as_deref(),
        _ => None,
    };
    matches!(list.map(|v| &v.expr), Some(Expr::Ident(id)) if matches!(id.trim_start_matches('.'), "children" | "descendants"))
}

fn boolean_field(base: &Expr, field: &str, action: Option<&str>) -> bool {
    if node_expression(base) {
        return field == "in_section";
    }
    if !matches!(base, Expr::Ident(id) if id.trim_start_matches('.') == "arguments") {
        return true;
    }
    !matches!(
        (action, field),
        (
            Some(
                "set-property"
                    | "unset-value"
                    | "restore-value"
                    | "delete-property"
                    | "add-property"
                    | "append-list-item"
            ),
            "property"
        ) | (Some("move-node"), "direction" | "sibling" | "destination")
            | (Some("create-node"), "child-type")
    )
}

fn can_return_boolean(expr: &Expr, action: Option<&str>) -> bool {
    match expr {
        Expr::Literal(value) => matches!(value, LiteralValue::Boolean(_)),
        Expr::List(_) | Expr::Map(_) | Expr::Struct(_) | Expr::Ident(_) => false,
        Expr::Select(field) => {
            field.test || boolean_field(&field.operand.expr, &field.field, action)
        }
        Expr::Call(call) => match call.func_name.as_str() {
            operators::INDEX => match &call.args[1].expr {
                Expr::Literal(LiteralValue::String(key)) => {
                    boolean_field(&call.args[0].expr, key.inner(), action)
                }
                _ => {
                    !matches!(&call.args[0].expr, Expr::Ident(id) if matches!(id.trim_start_matches('.'), "children" | "descendants"))
                }
            },
            operators::CONDITIONAL => call
                .args
                .iter()
                .skip(1)
                .all(|arg| can_return_boolean(&arg.expr, action)),
            operators::ADD
            | operators::SUBSTRACT
            | operators::NEGATE
            | operators::MULTIPLY
            | operators::DIVIDE
            | operators::MODULO
            | operators::MAP
            | operators::FILTER
            | "size"
            | "string"
            | "int"
            | "uint"
            | "double"
            | "bytes"
            | "timestamp"
            | "duration"
            | "listPosition"
            | "sourceRange" => false,
            _ => true,
        },
        _ => true,
    }
}

impl TagDefinitions {
    pub fn local_rules(&self, owner: &str) -> RuleLists {
        let mut result = RuleLists::default();
        for (_, rules) in self
            .contributions(owner)
            .filter(|(source, _)| *source == DeclarationSource::Project)
        {
            result.invariants.extend_from_slice(&rules.invariants);
            for (id, entries) in &rules.preconditions {
                result
                    .preconditions
                    .entry(id.clone())
                    .or_default()
                    .extend_from_slice(entries);
            }
        }
        result
    }

    pub(super) fn set_rules(&mut self, owner: &str, text: &str) -> Result<(), String> {
        let updated = RuleLists::from_draft(text)?;
        if self.local_rules(owner) == updated {
            return Ok(());
        }
        let mut candidate = self.clone();
        if candidate.custom.contains_key(owner)
            && let Some(ext) = candidate.extensions.get_mut(owner)
        {
            ext.rules = RuleLists::default();
        }
        if let Some(tag) = candidate.custom.get_mut(owner) {
            tag.rules = updated;
        } else {
            candidate
                .extensions
                .entry(owner.to_string())
                .or_default()
                .rules = updated;
        }
        candidate.validate_rules(PrototypeEdges::All)?;
        *self = candidate;
        Ok(())
    }

    fn contributions<'a>(
        &'a self,
        owner: &str,
    ) -> impl Iterator<Item = (DeclarationSource, &'a RuleLists)> {
        self.formats
            .get(owner)
            .map(|t| (DeclarationSource::Format, &t.rules))
            .into_iter()
            .chain(
                self.custom
                    .get(owner)
                    .map(|t| (DeclarationSource::Project, &t.rules)),
            )
            .chain(
                self.extensions
                    .get(owner)
                    .map(|t| (DeclarationSource::Project, &t.rules)),
            )
    }

    fn declarations<'a>(
        &'a self,
        owner: &'a str,
    ) -> impl Iterator<Item = (DeclarationSource, &'a RuleLists)> {
        self.formats
            .get(owner)
            .into_iter()
            .flat_map(|tag| &tag.provider_rules)
            .map(|rules| (DeclarationSource::Format, rules))
            .chain(self.contributions(owner))
    }

    pub fn declared_rules(&self) -> impl Iterator<Item = ResolvedRule<'_>> {
        self.tag_names().flat_map(|id| {
            self.declarations(id)
                .flat_map(move |(source, lists)| lists.iter(id, source))
        })
    }

    pub fn has_invariants(&self) -> bool {
        self.rule_owners().any(|id| {
            self.declarations(id)
                .any(|(_, lists)| !lists.invariants.is_empty())
        })
    }

    pub fn has_preconditions(&self) -> bool {
        self.rule_owners().any(|id| {
            self.declarations(id)
                .any(|(_, lists)| !lists.preconditions.is_empty())
        })
    }

    fn rule_owners(&self) -> impl Iterator<Item = &str> {
        self.custom
            .keys()
            .chain(self.extensions.keys())
            .chain(self.formats.keys())
            .map(String::as_str)
    }

    pub(super) fn validate_rules(&self, edges: PrototypeEdges) -> Result<(), String> {
        for owner in self.rule_owners() {
            let mut ids = BTreeSet::new();
            for (source, lists) in self.declarations(owner) {
                lists.validate(owner)?;
                for action in lists.preconditions.keys() {
                    let recognized = self.known_rule_action(action)
                        || self.deferred_tags.contains(action)
                        || (matches!(edges, PrototypeEdges::BeforeFormatResolution)
                            && action
                                .split_once('.')
                                .is_some_and(|(ns, _)| self.package_namespaces.contains(ns)));
                    if !recognized {
                        return Err(format!("#{owner}: unknown action @{action}"));
                    }
                }
                for entry in lists.iter(owner, source) {
                    if !ids.insert((entry.action, &entry.rule.name))
                        && source == DeclarationSource::Project
                    {
                        return Err(format!("{}: duplicate rule", entry.id()));
                    }
                }
            }
        }
        Ok(())
    }

    fn known_rule_action(&self, id: &str) -> bool {
        Self::builtin_action(id) || self.matches_tag(id, &[], ACTION)
    }

    fn builtin_action(id: &str) -> bool {
        matches!(
            id,
            "set-property"
                | "create-node"
                | "delete-node"
                | "move-node"
                | "unset-value"
                | "restore-value"
                | "append-list-item"
                | "add-property"
                | "delete-property"
        )
    }

    /// Resolve one action independently of its grants, or invariants when action is absent.
    pub fn rules<'a>(
        &'a self,
        base: &'a str,
        tags: &'a [String],
        action: Option<&'a str>,
    ) -> Result<Vec<ResolvedRule<'a>>, AssignmentError> {
        let mut actions = BTreeSet::new();
        let mut roots = Vec::new();
        if let Some(id) = action {
            actions.insert(id);
            let prototype = if !Self::builtin_action(id) && self.matches_tag(id, &[], ACTION) {
                id
            } else {
                ACTION
            };
            self.visit_prototypes(std::iter::once(prototype), |name| {
                actions.insert(name);
            })?;
            roots.push(prototype);
        }
        if self.contains_tag(base) {
            roots.push(base);
        }
        roots.extend(tags.iter().map(String::as_str));
        let scope = match action {
            Some(_) => RuleScope::Preconditions(actions),
            None => RuleScope::Invariants,
        };
        let mut result = Vec::new();
        self.visit_prototypes(roots.into_iter(), |owner| {
            for (source, lists) in self.contributions(owner) {
                result.extend(
                    lists
                        .iter(owner, source)
                        .filter(|r| scope.includes(r.action)),
                );
            }
        })?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::tags::{DeclarationValue, FormatTag};
    use std::error::Error;

    const CONFIG: &str = r#"schema: 1
tag-definitions:
  task.markDone: {base: system.action}
  task.task:
    invariants:
      - {name: progress, formula: '!has(entity.properties.frequency) || !entity.properties.active || entity.properties.count < entity.properties.frequency', message: Check frequency}
    preconditions:
      task.markDone: [{name: ready, formula: 'true', message: Check status}]
  task.recurring:
    base: task.task
    preconditions:
      task.markDone: [{name: ready, formula: 'today >= entity.properties.start', message: Wait}]
  reminder: {base: task.task}
"#;

    #[test]
    fn union_keeps_same_names_on_distinct_owners() -> Result<(), Box<dyn Error>> {
        let mut defs = Config::from_yaml(CONFIG)?.tag_definitions;
        let tags = ["reminder".into()];
        let checks = defs.rules("task.recurring", &tags, Some("task.markDone"))?;
        assert_eq!(
            checks.iter().map(|r| r.owner).collect::<Vec<_>>(),
            ["task.task", "task.recurring"]
        );
        assert_eq!(defs.rules("task.recurring", &tags, None)?.len(), 1);
        defs.custom
            .get_mut("task.recurring")
            .ok_or("missing")?
            .rules
            .preconditions
            .clear();
        assert_eq!(
            defs.rules("task.recurring", &tags, Some("task.markDone"))?
                .len(),
            1
        );
        Ok(())
    }

    #[test]
    fn built_in_actions_inherit_action_preconditions() -> Result<(), Box<dyn Error>> {
        let config = Config::from_yaml(
            "schema: 1
tag-definitions:
  delete-node: {color: '#123456'}
tag-extensions:
  system.action:
    preconditions:
      system.action: [{name: frozen, formula: 'false', message: Locked}]
      delete-node: [{name: keep, formula: 'false', message: Keep}]",
        )?;
        let checks = config
            .tag_definitions
            .rules("system.node", &[], Some("delete-node"))?;
        assert_eq!(checks.len(), 2);
        assert!(checks.iter().any(|r| r.action == Some(ACTION)));
        Ok(())
    }

    #[test]
    fn direct_boolean_facts_and_action_selectors() {
        let config = CONFIG.replace("task.markDone: [", "set-property: [");
        for formula in [
            "node.in_section",
            r#"node["in_section"]"#,
            "children[0].in_section",
            "arguments.value",
        ] {
            assert!(
                Config::from_yaml(&config.replace("today >= entity.properties.start", formula))
                    .is_ok(),
                "{formula}"
            );
        }
        for formula in ["arguments.property", r#"arguments["property"]"#] {
            assert!(
                Config::from_yaml(&config.replace("today >= entity.properties.start", formula))
                    .is_err(),
                "{formula}"
            );
        }
    }

    #[test]
    fn invalid_declarations_fail_before_use() {
        for invalid in [
            "message: ''",
            "name: extra",
            "unknown: value",
            "formula: 'true'",
        ] {
            assert!(Config::from_yaml(&CONFIG.replace("message: Wait", invalid)).is_err());
        }
        for formula in [
            "node.name",
            r#"node["name"]"#,
            "children[0].name",
            "children.only().name",
            r#"descendants[0]["label"]"#,
            "entity.label",
            "children.size()",
            r#"node.name != "" ? 0 : true"#,
            "today",
            "arguments.value",
            "now",
            "setProperty(arguments)",
            "(",
            "42",
            "null",
        ] {
            let expression = "!has(entity.properties.frequency) || !entity.properties.active || entity.properties.count < entity.properties.frequency";
            assert!(
                Config::from_yaml(&CONFIG.replace(expression, formula)).is_err(),
                "{formula}"
            );
        }
        assert!(
            Config::from_yaml(&CONFIG.replace(
                "today >= entity.properties.start",
                "arguments.property + arguments.value"
            ))
            .is_err()
        );
        assert!(Config::from_yaml(&CONFIG.replace("task.markDone: [", "unknown: [")).is_err());
        assert!(
            Config::from_yaml(&CONFIG.replace(
                "message: Wait}]",
                "message: Wait}, {name: ready, formula: 'true', message: Second}]"
            ))
            .is_err()
        );
    }

    #[test]
    fn another_grant_cannot_bypass_an_action_or_replace_provider_rules()
    -> Result<(), Box<dyn Error>> {
        let mut defs = TagDefinitions::default();
        let action = "task.markDone";
        let mut base = FormatTag {
            is_node: false,
            type_tag: Some(ACTION.into()),
            fields: BTreeMap::from([(
                "system.action.call".into(),
                DeclarationValue::Text("applyWorkspace(arguments)".into()),
            )]),
            ..Default::default()
        };
        let rule = Rule {
            name: "ready".into(),
            formula: "false".into(),
            message: "Wait".into(),
            description: None,
        };
        base.rules
            .preconditions
            .insert(action.into(), vec![rule.clone()]);
        let grant = FormatTag {
            workspace_actions: vec![action.into()],
            ..Default::default()
        };
        let mut task = grant.clone();
        task.rules
            .preconditions
            .insert(action.into(), vec![rule.clone()]);
        defs.resolve_formats(
            [
                (action.into(), base),
                ("task.task".into(), task),
                ("task.other".into(), grant),
            ]
            .into(),
            Default::default(),
        )?;
        let assigned = ["task.other".into()];
        assert_eq!(defs.rules("task.task", &assigned, Some(action))?.len(), 2);
        let providers = defs.formats.clone();
        let original = defs.action_declarations("task.task", &assigned)?;
        let grant = original
            .iter()
            .find(|a| a.target == action)
            .ok_or("missing grant")?;
        assert_eq!(grant.granted_by, ["task.task", "task.other"]);
        let draft = serde_json::to_string(&[
            r#"{"name":"later","formula":"false","message":"Not yet","action":"task.markDone"}"#,
        ])?;
        defs.set_rules("task.other", &draft)?;
        assert_eq!(defs.rules("task.task", &assigned, Some(action))?.len(), 3);
        assert_eq!(defs.action_declarations("task.task", &assigned)?, original);
        defs.set_rules("task.other", "[]")?;
        assert_eq!(defs.rules("task.task", &assigned, Some(action))?.len(), 2);
        assert_eq!(defs.formats, providers);
        defs.extensions
            .entry("task.task".into())
            .or_default()
            .rules
            .preconditions
            .insert(action.into(), vec![rule]);
        assert!(defs.validate_rules(PrototypeEdges::All).is_err());
        Ok(())
    }
}
