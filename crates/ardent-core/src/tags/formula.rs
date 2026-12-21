use super::{
    Contribution, DeclarationValue, PROPERTY, Program, PropertyDefinition, PropertyReceiver,
    ResolvedProperty, TagDefinitions, ValueType,
};
use crate::commands::Operation;
use crate::view::FieldValue;
use ardent_model as model;
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::HashSet;

pub const REPLACE: &str = "replace(this)";
pub const UNION: &str = "union(this)";
const FORMULA: &str = "system.property.formula";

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

pub(super) fn compile(text: &str) -> Result<Program, String> {
    let program = Program::compile(text).map_err(|error| error.to_string())?;
    let references = program.references();
    if let Some(name) = Operation::function_names()
        .iter()
        .find(|name| references.has_function(name))
    {
        return Err(format!("Action call {name} is unavailable in formulas"));
    }
    Ok(program)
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
            Self::Expression(text) => Some(text.trim()),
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

    pub fn custom_formula<'a>(&'a self, definition: &'a PropertyDefinition) -> Option<&'a str> {
        self.formula(definition)
            .filter(|text| !matches!(*text, REPLACE | UNION))
    }

    /// Only project declarations with custom expressions need the component evaluator.
    pub fn project_formulas(
        &self,
    ) -> impl Iterator<Item = (&str, String, PropertyDefinition, String)> {
        self.project_members().flat_map(move |(owner, members)| {
            members.iter().filter_map(move |(name, member)| {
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
                values.push(value.value());
            }
        })
        .ok()?;
        values.extend(contributions.into_iter().cloned());
        union_lists(kind, values)
    }

    pub(super) fn prototype_formula(&self, base: &str) -> FormulaSetting {
        match self.inherited_expression(base) {
            Some(REPLACE) => FormulaSetting::Inherit,
            Some(text) => FormulaSetting::Expression(text.into()),
            None => FormulaSetting::Cleared,
        }
    }

    pub fn formula<'a>(&'a self, definition: &'a PropertyDefinition) -> Option<&'a str> {
        if definition.formula != FormulaSetting::Inherit {
            return definition.formula.expression();
        }
        self.inherited_expression(self.property_base(definition.kind()))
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
}

impl PropertyDefinition {
    pub(super) fn validate_formula(
        &self,
        key: &str,
        expression: Option<&str>,
    ) -> Result<(), String> {
        let Some(text) = expression.filter(|text| *text != REPLACE) else {
            return Ok(());
        };
        if ValueType::Formula.parse(text).is_none() {
            return Err(format!("{key}: invalid or impure formula"));
        }
        self.validate_union(key, text)
    }

    pub(super) fn validate_union(&self, key: &str, text: &str) -> Result<(), String> {
        if text.contains("union")
            && self.kind().and_then(ValueType::item_type).is_none()
            && Program::compile(text)
                .is_ok_and(|program| program.references().has_function("union"))
        {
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
            input_dependent: false,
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
        let error = Config::from_yaml(base)
            .expect_err("scalar union")
            .to_string();
        assert!(
            error.contains("review.priority") && error.contains("union"),
            "{error}"
        );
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
    fn legacy_computation_survives_migration_and_checks_the_result_kind()
    -> Result<(), Box<dyn Error>> {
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
        let error =
            Config::from_yaml(&config.replace("'1'", "'union(this)'")).expect_err("scalar union");
        assert!(
            error.to_string().contains("union requires a list"),
            "{error}"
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
