mod location;

use super::{
    Contribution, DeclarationValue, PROPERTY, Program, PropertyDefinition, PropertyReceiver,
    ResolvedProperty, TagDefinitions, ValueType,
};
use crate::commands::Operation;
use crate::view::FieldValue;
use ardent_model as model;
use location::Reference;
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::HashSet;
use std::fmt::Display;

pub const REPLACE: &str = "replace(this)";
pub const UNION: &str = "union(this)";
const FORMULA: &str = "system.property.formula";

/// Preserve prototype order and provenance even when a nearer value wins replacement.
#[derive(Serialize)]
struct ListContributions<'a>(Vec<(&'a str, &'a DeclarationValue)>);

impl ListContributions<'_> {
    fn union(
        &self,
        kind: ValueType,
        extra: impl IntoIterator<Item = FieldValue>,
    ) -> Option<FieldValue> {
        let values = self.0.iter().map(|(_, value)| value.value()).chain(extra);
        union_lists(kind, values.collect())
    }
}

#[derive(Serialize)]
pub(super) struct PrototypeContributions<'a> {
    effective: Option<FieldValue>,
    lists: Option<ListContributions<'a>>,
}

impl PrototypeContributions<'_> {
    pub(super) fn effective(&self) -> Option<&FieldValue> {
        self.effective.as_ref()
    }
}

/// Typed inputs for a caller evaluating a property formula on a tag or node.
pub struct PropertyInputs<'a> {
    pub local: Option<&'a FieldValue>,
    pub replacement: Option<&'a FieldValue>,
    pub key: &'a str,
    pub kind: ValueType,
    defs: &'a TagDefinitions,
    receiver: PropertyReceiver<'a>,
    child_default: Option<&'a FieldValue>,
}

impl PropertyInputs<'_> {
    /// Walk and deduplicate contributions only when the expression requests the union.
    pub fn union(&self) -> Option<FieldValue> {
        self.kind.item_type()?;
        let (base, tags) = self.receiver.prototypes();
        let own = match self.receiver {
            PropertyReceiver::Tag(_) => None,
            PropertyReceiver::Node { .. } => self.local,
        };
        self.defs.union_value(
            base,
            tags,
            self.key,
            self.kind,
            self.child_default.into_iter().chain(own),
        )
    }
}

pub(super) fn diagnostic(prefix: &str, reason: impl Display) -> String {
    let line = prefix.matches('\n').count() + 1;
    let column = prefix
        .rsplit('\n')
        .next()
        .unwrap_or_default()
        .chars()
        .count()
        + 1;
    format!("line {line}, column {column}: {reason}")
}

pub(super) fn compile(text: &str) -> Result<Program, String> {
    let program = Program::compile(text).map_err(|errors| match errors.errors.first() {
        Some(error) => format!(
            "line {}, column {}: {}",
            error.pos.0, error.pos.1, error.msg
        ),
        None => errors.to_string(),
    })?;
    check_purity(&program)?;
    Ok(program)
}

pub(super) fn validate_expression(key: &str, text: &str) -> Result<(), String> {
    if let Ok(program) = Program::compile(text) {
        check_purity(&program).map_err(|reason| format!("{key}: {reason}"))?;
    }
    Ok(())
}

fn check_purity(program: &Program) -> Result<(), String> {
    let references = program.references();
    if let Some(name) = Operation::function_names()
        .iter()
        .find(|name| references.has_function(name))
    {
        let reason = format!("Action call {name} is unavailable in formulas");
        return Err(Reference::Call(name).diagnostic(program, &reason));
    }
    Ok(())
}

pub(super) fn check_invariant_inputs(program: &Program) -> Result<(), String> {
    let references = program.references();
    if let Some(name) = ["arguments", "today", "now"]
        .into_iter()
        .find(|key| references.has_variable(key))
    {
        return Err(
            Reference::Input(name).diagnostic(program, "invariants cannot read arguments or time")
        );
    }
    Ok(())
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum FormulaSetting {
    #[default]
    Inherit,
    Cleared,
    /// Only during decoding, until the declaring owner can resolve legacy computed expressions.
    LegacyCleared,
    Expression(String),
}

impl FormulaSetting {
    pub fn local(&self) -> Option<&str> {
        match self {
            Self::Inherit => None,
            Self::Cleared | Self::LegacyCleared => Some(""),
            Self::Expression(text) => Some(text),
        }
    }

    pub fn expression(&self) -> Option<&str> {
        match self {
            Self::Expression(text) => Some(text),
            Self::Inherit => Some(REPLACE),
            Self::Cleared | Self::LegacyCleared => None,
        }
    }
}

impl Serialize for FormulaSetting {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        if let Some(text) = self.local() {
            map.serialize_entry("formula", &(!text.is_empty()).then_some(text))?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for FormulaSetting {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Settings {
            #[serde(default, deserialize_with = "read")]
            formula: FormulaSetting,
            #[serde(default, rename = "inherit-value", deserialize_with = "read_legacy")]
            legacy: Option<FieldValue>,
        }
        fn read_legacy<'de, D: Deserializer<'de>>(
            input: D,
        ) -> Result<Option<FieldValue>, D::Error> {
            FieldValue::deserialize(input).map(Some)
        }
        fn read<'de, D: Deserializer<'de>>(input: D) -> Result<FormulaSetting, D::Error> {
            match Option::<FieldValue>::deserialize(input)? {
                None => Ok(FormulaSetting::Cleared),
                Some(FieldValue::Text(text)) => Ok(FormulaSetting::Expression(text)),
                _ => Err(serde::de::Error::custom("expected a formula or null")),
            }
        }
        let Settings { formula, legacy } = Settings::deserialize(input)?;
        match (formula, legacy) {
            (setting, None) => Ok(setting),
            (Self::Inherit, Some(FieldValue::Flag(true))) => Ok(Self::Inherit),
            (Self::Inherit, Some(FieldValue::Flag(false))) => Ok(Self::LegacyCleared),
            _ => Err(serde::de::Error::custom(
                "conflicting or invalid formula and inherit-value settings",
            )),
        }
    }
}

pub(super) fn union_lists(kind: ValueType, values: Vec<FieldValue>) -> Option<FieldValue> {
    let item = kind.item_type()?;
    let lists = values
        .iter()
        .map(|value| kind.list_items(value))
        .collect::<Option<Vec<_>>>()?;
    let mut keys = HashSet::new();
    let items = model::union(lists, |_, value| {
        item.choice_key(value).map(|key| keys.insert(key)).ok_or(())
    })
    .ok()??;
    kind.collect_list(items)
}

impl TagDefinitions {
    /// Read the validated binding before a custom formula replaces its effective value.
    pub fn property_inputs<'a>(
        &'a self,
        receiver: PropertyReceiver<'a>,
        key: &'a str,
        kind: ValueType,
        child_default: Option<&'a Option<FieldValue>>,
        bound: &'a ResolvedProperty,
    ) -> PropertyInputs<'a> {
        let replacement = bound.effective.as_ref().ok().and_then(Option::as_ref);
        let local = match &bound.local {
            Some(Contribution::Set(value)) => Some(value),
            _ => None,
        };
        PropertyInputs {
            local,
            replacement,
            defs: self,
            receiver,
            key,
            kind,
            child_default: child_default.and_then(Option::as_ref),
        }
    }

    /// Only list properties can use the built-in union without CEL validation.
    pub fn uses_union(&self, definition: &PropertyDefinition) -> bool {
        definition.supports_union() && self.formula(definition) == Some(UNION)
    }

    pub fn custom_formula<'a>(&'a self, definition: &'a PropertyDefinition) -> Option<&'a str> {
        self.formula(definition)
            .filter(|text| *text != REPLACE && (*text != UNION || !definition.supports_union()))
    }

    /// Include inline formulas from enabled plugins even when no receiver uses the tag.
    pub fn declared_formulas(
        &self,
    ) -> impl Iterator<Item = (&str, String, PropertyDefinition, String)> {
        self.tag_names().flat_map(move |owner| {
            self.declared_members(owner)
                .filter_map(move |(name, member)| {
                    let def = member.property_definition();
                    let text = self.custom_formula(&def)?.to_owned();
                    Some((owner, format!("{owner}.{name}"), def, text))
                })
        })
    }

    pub fn union_value<'a>(
        &self,
        base: &str,
        tags: &[String],
        key: &str,
        kind: ValueType,
        contributions: impl IntoIterator<Item = &'a FieldValue>,
    ) -> Option<FieldValue> {
        if matches!(key, "system.tag.invariants" | "system.action.preconditions") {
            let action = (key == "system.action.preconditions").then_some(base);
            let rules = self.rules(base, tags, action).ok()?;
            return Some(FieldValue::Texts(rules.iter().map(|r| r.id()).collect()));
        }
        if key == "system.tag.requires" {
            return Some(FieldValue::Texts(
                self.requirements(base, tags).ok()?.into_keys().collect(),
            ));
        }
        if key == "system.root.commands" {
            return self.command_union(base, tags).0;
        }
        self.list_contributions(base, tags, key)
            .ok()?
            .union(kind, contributions.into_iter().cloned())
    }

    fn list_contributions<'a>(
        &'a self,
        base: &'a str,
        tags: &'a [String],
        key: &str,
    ) -> Result<ListContributions<'a>, super::AssignmentError> {
        let mut values = Vec::new();
        let roots = Some(base)
            .filter(|id| self.contains_tag(id))
            .into_iter()
            .chain(tags.iter().map(String::as_str));
        self.visit_prototypes(roots, |owner| {
            if let Some(value) = self
                .local_tag_field_value(owner, key)
                .or_else(|| self.formats.get(owner)?.fields.get(key))
            {
                values.push((owner, value));
            }
        })?;
        Ok(ListContributions(values))
    }

    pub(super) fn prototype_contributions<'a>(
        &'a self,
        base: &'a str,
        key: &str,
        definition: &PropertyDefinition,
    ) -> Result<PrototypeContributions<'a>, super::AssignmentError> {
        let lists = definition
            .kind()
            .and_then(ValueType::item_type)
            .map(|_| self.list_contributions(base, &[], key))
            .transpose()?;
        Ok(PrototypeContributions {
            effective: self.prototype_field_value(base, &[], key),
            lists,
        })
    }

    pub(super) fn prototype_formula(&self, base: &str) -> FormulaSetting {
        match self.inherited_expression(base) {
            Some(REPLACE) => FormulaSetting::Inherit,
            Some(text) => FormulaSetting::Expression(text.into()),
            None => FormulaSetting::Cleared,
        }
    }

    pub fn formula<'a>(&'a self, definition: &'a PropertyDefinition) -> Option<&'a str> {
        let text = if definition.formula == FormulaSetting::Inherit {
            self.inherited_expression(self.property_base(definition.kind()))
        } else {
            definition.formula.expression()
        }?;
        Some(match text.trim() {
            REPLACE => REPLACE,
            UNION if definition.supports_union() => UNION,
            _ => text,
        })
    }

    pub(super) fn inherited_expression(&self, base: &str) -> Option<&str> {
        if base == PROPERTY && !self.extensions.contains_key(PROPERTY) {
            return Some(REPLACE);
        }
        let mut result = Some(REPLACE);
        self.visit_prototypes([base].into_iter(), |owner| {
            if let Some(DeclarationValue::Text(text)) =
                self.formats.get(owner).and_then(|f| f.fields.get(FORMULA))
            {
                result = Some(text.as_str());
            }
            if let Some(fields) = self.tag_fields(owner) {
                if fields.owned_empty.contains(FORMULA) {
                    result = None;
                } else if let Some(DeclarationValue::Text(text)) = fields.fields.get(FORMULA) {
                    result = Some(text.as_str());
                }
            }
        })
        .ok()?;
        result
    }

    pub(super) fn validate_saved_formula(
        &self,
        key: &str,
        definition: &PropertyDefinition,
    ) -> Result<(), String> {
        // The evaluator reports saved syntax and type errors on the property for repair.
        if let Some(text) = self.formula(definition).filter(|text| *text != REPLACE)
            && let Ok(program) = Program::compile(text)
        {
            check_purity(&program).map_err(|reason| format!("{key}: {reason}"))?;
            // An inherited formula belongs to the type provider, outside the property editor.
            if definition.formula == FormulaSetting::Inherit {
                definition.check_union(key, &program)?;
            }
        }
        Ok(())
    }
}

impl PropertyDefinition {
    fn supports_union(&self) -> bool {
        self.kind().and_then(ValueType::item_type).is_some()
    }

    pub(super) fn check_union(&self, key: &str, program: &Program) -> Result<(), String> {
        if !self.supports_union() && program.references().has_function("union") {
            return Err(format!("{key}: union requires a list"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Config, properties::DeclarationField, tags::PropertyBinding, yaml};
    use std::error::Error;

    #[test]
    fn union_of_command_references_does_not_create_grants() -> Result<(), Box<dyn Error>> {
        use crate::tags::{FormatTag, Source};
        let mut defs = TagDefinitions::default();
        for owner in ["demo.a", "demo.b"] {
            defs.formats.insert(
                owner.into(),
                FormatTag {
                    commands: [("demo.sort".into(), "Sort".into())].into(),
                    is_node: false,
                    ..Default::default()
                },
            );
        }
        let tags = vec!["demo.b".into()];
        let key = "system.root.commands";
        assert_eq!(
            defs.formula(&defs.property_definition(key).ok_or("commands")?),
            Some(UNION)
        );
        assert_eq!(
            defs.prototype_field_value("demo.a", &tags, key),
            Some(FieldValue::Texts(vec![">demo.sort".into()]))
        );
        assert_eq!(defs.commands("demo.a", &tags).len(), 1);
        let property = ResolvedProperty {
            local: None,
            calculation: None,
            read_contribution: false,
            effective: Ok(defs.prototype_field_value("demo.a", &tags, key)),
        };
        assert_eq!(
            defs.property_origin(
                PropertyReceiver::Node {
                    base: "demo.a",
                    tags: &tags,
                    path: "node"
                },
                key,
                &property,
                None
            )
            .sources,
            [Source::Entity("demo.a"), Source::Entity("demo.b")]
        );
        assert!(defs.formats["demo.a"].workspace_actions.is_empty());
        Ok(())
    }

    #[test]
    fn formula_ownership_survives_serialization() -> Result<(), Box<dyn Error>> {
        for (setting, expected, effective) in [
            ("", None, Some(REPLACE)),
            (", inherit-value: true", None, Some(REPLACE)),
            (", inherit-value: false", Some(""), None),
            (", formula: null", Some(""), None),
            (", formula: \"null\"", Some("null"), Some("null")),
            (
                ", formula: \"this.value * 2\"",
                Some("this.value * 2"),
                Some("this.value * 2"),
            ),
        ] {
            let input = format!(
                "schema: 1\ntag-definitions:\n  review:\n    properties:\n      priority: {{type: integer{setting}}}\n"
            );
            let defs = Config::from_yaml(&input)?.tag_definitions;
            let (_, member) = defs
                .project_property_source("review.priority")
                .ok_or("missing property")?;
            assert_eq!(
                member
                    .local_declaration_value(DeclarationField::PropertyFormula)
                    .as_deref(),
                expected
            );
            assert_eq!(defs.formula(&member.property_definition()), effective);
            let saved = yaml::to_string(member)?;
            assert!(!saved.contains("inherit-value"));
            let parsed: crate::tags::MemberDefinition = serde_saphyr::from_str(&saved)?;
            assert_eq!(member, &parsed);
        }
        let base = "schema: 1\ntag-definitions:\n  review:\n    properties:\n      priority: {type: integer, formula: 'union(this)'}\n";
        let defs = Config::from_yaml(base)?.tag_definitions;
        let def = defs
            .declared_property_definition("review.priority")
            .ok_or("priority")?;
        assert_eq!(defs.custom_formula(&def), Some(UNION));
        assert!(!defs.uses_union(&def));
        assert!(
            Config::from_yaml(&base.replace("formula: 'union(this)'", "inherit-value: null"))
                .is_err()
        );
        let conflict =
            Config::from_yaml(&base.replace("'union(this)'", "null, inherit-value: true"))
                .expect_err("competing settings")
                .to_string();
        assert!(
            conflict.contains("review.priority") && conflict.contains("formula and inherit-value"),
            "{conflict}"
        );
        Ok(())
    }

    #[test]
    fn only_valid_built_ins_ignore_surrounding_whitespace() -> Result<(), Box<dyn Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      labels: {type: list<string>, formula: "\n  union(this) "}
      count: {type: integer, formula: " replace(this) "}
      invalid: {type: integer, formula: "\n  union(this) "}
"#,
        )?
        .tag_definitions;
        for (name, effective, custom) in [
            ("labels", UNION, None),
            ("count", REPLACE, None),
            ("invalid", "\n  union(this) ", Some("\n  union(this) ")),
        ] {
            let def = defs
                .declared_property_definition(&format!("review.{name}"))
                .ok_or("property")?;
            assert_eq!(defs.formula(&def), Some(effective));
            assert_eq!(defs.custom_formula(&def), custom);
        }
        Ok(())
    }

    #[test]
    fn legacy_computation_survives_migration_for_validation() -> Result<(), Box<dyn Error>> {
        let config = "schema: 1
tag-definitions:
  review:
    properties: {score: {type: integer, inherit-value: false}}
    computed:
      review.score: {formula: '1'}
";
        let defs = Config::from_yaml(config)?.tag_definitions;
        assert_eq!(defs.authored_formula("review.score"), Some("1"));
        assert!(
            Config::from_yaml(&config.replace("inherit-value: false", "formula: null")).is_err()
        );
        let saved = Config::from_yaml(&config.replace("'1'", "'union(this)'"))?;
        assert_eq!(
            saved.tag_definitions.authored_formula("review.score"),
            Some(UNION)
        );
        Ok(())
    }

    #[test]
    fn union_collects_raw_contributions_once_and_restore_removes_only_the_local_input()
    -> Result<(), Box<dyn Error>> {
        let mut defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      labels: {type: list<string>, formula: "union(this)"}
      numbers: {type: list<number>, formula: "union(this)"}
      links: {type: list<reference>, formula: "union(this)"}
    fields: {review.labels: [a, b], review.numbers: [2, 1], review.links: ['@[a]']}
  first:
    tags: [review]
    fields: {review.labels: [b, c], review.numbers: [1.0, 3], review.links: ['@[a]', '@[b]']}
  second:
    tags: [review]
    fields: {review.labels: [d]}
  combined:
    tags: [first, second]
    fields: {review.labels: [d, e, e]}
"#,
        )?
        .tag_definitions;
        let key = "review.labels";
        let mut def = defs.property_definition(key).ok_or("labels")?;
        def.formula = FormulaSetting::Expression("union(this).filter(x, true)".into());
        let bind = |base, tags: &[String], local| {
            defs.resolve_property(
                base,
                tags,
                key,
                PropertyBinding {
                    definition: Some(&def),
                    local,
                    ..Default::default()
                },
            )
        };
        let inherited = bind("combined", &[], None);
        let inputs = defs.property_inputs(
            PropertyReceiver::Node {
                base: "combined",
                tags: &[],
                path: "node",
            },
            key,
            ValueType::StringList,
            None,
            &inherited,
        );
        assert!(inputs.local.is_none());
        assert_eq!(
            inputs.replacement,
            Some(&FieldValue::Texts(vec!["d".into(), "e".into(), "e".into()]))
        );
        let tags = ["first".into(), "second".into()];
        let receiver = PropertyReceiver::Node {
            base: "",
            tags: &tags,
            path: "node",
        };
        let clear = bind("", &tags, Some(None));
        let cleared = defs.property_inputs(receiver, key, ValueType::StringList, None, &clear);
        assert!(cleared.replacement.is_none());
        assert_eq!(
            cleared.union(),
            Some(FieldValue::Texts(
                ["a", "b", "c", "d"].map(String::from).into()
            ))
        );
        let own = Some(FieldValue::Texts(vec!["d".into(), "e".into(), "e".into()]));
        let bound = bind("", &tags, Some(own.clone()));
        let assigned = defs.property_inputs(receiver, key, ValueType::StringList, None, &bound);
        assert_eq!(assigned.replacement, own.as_ref());
        assert_eq!(assigned.union(), inputs.union());
        assert_eq!(
            defs.tag_property_value("combined", key).as_deref(),
            Some(r#"["a","b","c","d","e"]"#)
        );
        assert_eq!(
            defs.local_tag_field("combined", key).as_deref(),
            Some(r#"["d","e","e"]"#)
        );
        assert_eq!(
            defs.tag_property_value("combined", "review.links")
                .as_deref(),
            Some(r#"["@[a]","@[b]"]"#)
        );
        let numbers = defs
            .prototype_field_value("combined", &[], "review.numbers")
            .ok_or("numbers")?;
        let kind = defs
            .property_definition("review.numbers")
            .and_then(|d| d.kind())
            .ok_or("kind")?;
        assert_eq!(kind.list_display(&numbers).as_deref(), Some("[2,1,3]"));
        assert!(defs.union_value("", &[], key, kind, None).is_none());
        let empty = kind.list_parse("[]").ok_or("empty")?;
        assert_eq!(
            defs.union_value("", &[], key, kind, Some(&empty)),
            Some(empty)
        );
        defs.unset_tag_field("combined", key)?;
        assert_eq!(
            defs.tag_property_value("combined", key).as_deref(),
            Some(r#"["a","b","c","d"]"#)
        );
        defs.restore_tag_field("combined", key)?;
        assert!(
            !defs
                .owned_empty_tag_fields("combined")
                .ok_or("combined")?
                .contains(key)
        );
        Ok(())
    }
}
