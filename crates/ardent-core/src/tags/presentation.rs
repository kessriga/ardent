use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use super::{AssignmentError, FormatTag, Members, TagDefinitions, TagReference, ValueType};

/// A tag-owned expression. Its key identifies the property declaration whose value it supplies.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum PropertyExpression<Cel = String> {
    Formula(Cel),
    Template(String),
    ConditionalTemplate { when: Cel, template: String },
}

impl<Cel> PropertyExpression<Cel> {
    /// Return the formula or the guard that must run before rendering the template.
    pub fn cel(&self) -> Option<&Cel> {
        match self {
            Self::Formula(formula) | Self::ConditionalTemplate { when: formula, .. } => {
                Some(formula)
            }
            Self::Template(_) => None,
        }
    }

    /// Bind or recover the CEL source while preserving the original template.
    pub fn map_cel<T>(self, map: impl FnOnce(Cel) -> T) -> PropertyExpression<T> {
        match self {
            Self::Formula(formula) => PropertyExpression::Formula(map(formula)),
            Self::ConditionalTemplate { when, template } => {
                PropertyExpression::ConditionalTemplate {
                    when: map(when),
                    template,
                }
            }
            Self::Template(text) => PropertyExpression::Template(text),
        }
    }
}

impl PropertyExpression {
    /// The authored expression as shown on its declaring tag.
    pub fn source(&self) -> &str {
        match self {
            Self::Template(text)
            | Self::ConditionalTemplate { template: text, .. }
            | Self::Formula(text) => text,
        }
    }
}

pub type TagExpressions = BTreeMap<String, PropertyExpression>;

/// Property formulas read typed scalars. Formulas in a tag's `computed` map read their display text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormulaOrigin {
    Property,
    Computed,
}

/// Effective tag expressions and the authors whose member names their inputs use.
#[derive(Default)]
pub struct PresentationSources {
    expressions: TagExpressions,
    expression_authors: BTreeMap<String, String>,
    field_authors: BTreeMap<String, String>,
}

impl PresentationSources {
    pub fn contains(&self, key: &str) -> bool {
        self.expressions.contains_key(key)
    }

    pub fn formula_origin(&self, key: &str) -> FormulaOrigin {
        if self.contains(key) {
            FormulaOrigin::Computed
        } else {
            FormulaOrigin::Property
        }
    }

    /// Select both the calculation and its lexical scope from the same contributor.
    pub fn for_field(
        &self,
        key: &str,
        supplied: Option<&str>,
    ) -> Option<(PropertyExpression, Option<&str>)> {
        let inherited = self.expressions.get(key);
        if let Some(raw) = supplied
            && (key == "system.node.label"
                || matches!(
                    inherited,
                    Some(
                        PropertyExpression::Template(_)
                            | PropertyExpression::ConditionalTemplate { .. }
                    )
                ))
        {
            if raw.is_empty() && inherited.is_none() {
                return None;
            }
            return Some((
                PropertyExpression::Template(raw.to_owned()),
                self.field_authors.get(key).map(String::as_str),
            ));
        }
        inherited.map(|expression| {
            (
                expression.clone(),
                self.expression_authors.get(key).map(String::as_str),
            )
        })
    }
}

#[derive(Deserialize)]
struct ListTag {
    description: String,
    #[serde(default)]
    tags: Vec<TagReference>,
    properties: Members,
    computed: TagExpressions,
}

static LIST_TAGS: LazyLock<Result<BTreeMap<String, FormatTag>, String>> = LazyLock::new(|| {
    let text = include_str!("../../../../guests/shared/list-tags.json");
    let resource: BTreeMap<String, ListTag> =
        serde_json::from_str(text).map_err(|e| e.to_string())?;
    Ok(resource
        .into_iter()
        .map(|(id, tag)| {
            (
                id,
                FormatTag {
                    format_plugin: Some("utils".to_owned()),
                    is_node: false,
                    description: Some(tag.description),
                    tags: tag.tags,
                    properties: tag.properties,
                    computed: tag.computed,
                    ..Default::default()
                },
            )
        })
        .collect())
});

impl TagDefinitions {
    /// Whether a prototype is supplied by the bundled list declarations.
    pub fn is_list_tag(id: &str) -> bool {
        LIST_TAGS.as_ref().is_ok_and(|tags| tags.contains_key(id))
    }

    /// Attach the shared mixins once when a format declares list items.
    pub fn load_list_tags(formats: &mut BTreeMap<String, FormatTag>) -> Result<(), String> {
        let declarations = LIST_TAGS.as_ref().map_err(Clone::clone)?;
        for (id, declaration) in declarations {
            if let Some(existing) = formats.get(id)
                && existing != declaration
            {
                return Err(format!(
                    "tag {id} conflicts with a bundled list declaration"
                ));
            }
            formats.insert(id.clone(), declaration.clone());
        }
        Ok(())
    }

    /// Include the shared mixins alongside the format types that refer to them.
    pub fn include_list_tags(formats: &mut BTreeMap<String, FormatTag>) -> Result<(), String> {
        if formats
            .values()
            .any(|t| t.tags.iter().any(|r| Self::is_list_tag(r.id())))
        {
            Self::load_list_tags(formats)?;
        }
        Ok(())
    }

    pub(super) fn validate_expressions(&self) -> Result<(), String> {
        for (id, expressions) in self
            .custom
            .iter()
            .map(|(id, t)| (id, &t.computed))
            .chain(self.formats.iter().map(|(id, t)| (id, &t.computed)))
            .filter(|(_, rules)| !rules.is_empty())
        {
            self.validate_expression_map(id, expressions)?;
        }
        for root in self.scanner_roots().filter(|r| !r.tag.computed.is_empty()) {
            root.bind(self)
                .validate_expression_map(root.owner, &root.tag.computed)?;
        }
        Ok(())
    }

    fn validate_expression_map(
        &self,
        id: &str,
        expressions: &TagExpressions,
    ) -> Result<(), String> {
        for (key, expression) in expressions {
            let Some((owner, _)) = key.rsplit_once('.') else {
                return Err(format!(
                    "{id}: expected a qualified computed property, found {key:?}"
                ));
            };
            if owner.starts_with("system.") && key != "system.node.label" {
                return Err(format!("{id}: {key} is supplied by the host"));
            }
            // Format declarations can arrive after project configuration is parsed.
            if !self.contains_tag(owner) && self.referenced_format_tags().contains(owner) {
                continue;
            }
            if key != "system.node.label" && owner != id && !self.matches_tag(id, &[], owner) {
                return Err(format!(
                    "{id}: {key} is unavailable through this tag's prototypes"
                ));
            }
            let definition = self.declared_property_definition(key);
            let kind = definition.and_then(|d| d.kind());
            match (expression, kind) {
                (
                    PropertyExpression::Template(_)
                    | PropertyExpression::ConditionalTemplate { .. },
                    Some(ValueType::String),
                )
                | (PropertyExpression::Formula(_), Some(_)) => {}
                _ => return Err(format!("{id}: invalid computed property {key}")),
            }
        }
        Ok(())
    }

    /// Expressions supplied through a tag's `computed` map, keyed by their destination declaration.
    pub fn computed_expressions(&self) -> impl Iterator<Item = (&String, &PropertyExpression)> {
        self.authored_expressions()
            .map(|(_, key, expression)| (key, expression))
            .chain(
                self.formats
                    .values()
                    .flat_map(|tag| &tag.provider_roots)
                    .flat_map(|root| &root.computed),
            )
    }

    /// Keep the author even when the expression supplies a property inherited from another tag.
    pub fn authored_expressions(
        &self,
    ) -> impl Iterator<Item = (&str, &String, &PropertyExpression)> {
        self.formats
            .iter()
            .map(|(owner, tag)| (owner, &tag.computed))
            .chain(
                self.custom
                    .iter()
                    .map(|(owner, tag)| (owner, &tag.computed)),
            )
            .flat_map(|(owner, expressions)| {
                expressions
                    .iter()
                    .map(move |(key, expr)| (owner.as_str(), key, expr))
            })
    }

    /// Whether any tag formula could read stored view inputs in the opened document.
    pub fn has_property_formulas(&self) -> bool {
        self.declared_formulas().next().is_some()
            || self.computed_expressions().any(|(_, expression)| {
                matches!(
                    expression,
                    PropertyExpression::Formula(_) | PropertyExpression::ConditionalTemplate { .. }
                )
            })
    }

    pub(super) fn expressions_on(&self, owner: &str) -> Option<&TagExpressions> {
        super::builtins::expressions(owner)
            .or_else(|| self.formats.get(owner).map(|tag| &tag.computed))
            .or_else(|| self.custom.get(owner).map(|tag| &tag.computed))
    }

    /// A declaration that calculates its own value cannot be written as an instance field.
    pub(super) fn computed_member(&self, key: &str) -> bool {
        let Some((owner, _)) = key.rsplit_once('.') else {
            return false;
        };
        self.expressions_on(owner)
            .is_some_and(|rules| rules.contains_key(key))
    }

    /// Return the effective expression on a tag before a particular node supplies its own values.
    pub fn tag_expression(&self, owner: &str, key: &str) -> Option<PropertyExpression> {
        let sources = self.presentation_sources(owner, &[]).ok()?;
        let supplied = self.tag_property_value(owner, key);
        sources
            .for_field(key, supplied.as_deref())
            .map(|(rule, _)| rule)
    }

    /// Resolve inherited expressions in the same order as property defaults.
    pub fn property_expressions(
        &self,
        type_tag: &str,
        tags: &[String],
    ) -> Result<TagExpressions, AssignmentError> {
        self.presentation_sources(type_tag, tags)
            .map(|sources| sources.expressions)
    }

    /// Include the author of the effective expression or template-valued field for lexical name resolution.
    pub fn presentation_sources(
        &self,
        type_tag: &str,
        tags: &[String],
    ) -> Result<PresentationSources, AssignmentError> {
        let mut sources = PresentationSources::default();
        let roots = Some(type_tag)
            .filter(|id| self.contains_tag(id))
            .into_iter()
            .chain(tags.iter().map(String::as_str));
        self.visit_prototypes(roots, |owner| {
            if let Some(expressions) = self.expressions_on(owner) {
                for (key, expression) in expressions {
                    sources.expressions.insert(key.clone(), expression.clone());
                    sources
                        .expression_authors
                        .insert(key.clone(), owner.to_owned());
                    sources.field_authors.remove(key);
                }
            }
            if let Some(fields) = self.tag_fields(owner) {
                sources.field_authors.extend(
                    fields
                        .fields
                        .keys()
                        .chain(&fields.owned_empty)
                        .map(|key| (key.clone(), owner.to_owned())),
                );
            }
        })?;
        Ok(sources)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::view::{FieldValue, Fields};

    #[test]
    fn list_formats_share_declarations_and_service_keeps_its_inputs()
    -> Result<(), Box<dyn std::error::Error>> {
        let project = include_str!("../../../../examples/.ardent/config.yaml");
        for providers in [vec!["yaml"], vec!["markdown"], vec!["yaml", "markdown"]] {
            let mut definitions = Config::from_yaml(project)?.tag_definitions;
            let formats = providers
                .iter()
                .map(|format| {
                    (
                        format!("{format}.item"),
                        FormatTag {
                            tags: vec![TagReference::Prototype("utils.li".into())],
                            ..Default::default()
                        },
                    )
                })
                .collect();
            definitions.resolve_formats(formats, Default::default())?;
            let assigned = ["service".into()];
            for format in &providers {
                let item = format!("{format}.item");
                let keys = definitions.property_keys(&item, &assigned)?;
                for key in [
                    "utils.li.index",
                    "utils.li.item-label",
                    "system.node.label",
                    "utils.labeled.key-value",
                ] {
                    assert_eq!(keys.iter().filter(|k| *k == key).count(), 1, "{keys:?}");
                }
                assert_eq!(
                    definitions
                        .prototype_value(&item, &assigned, "utils.labeled.key-name")
                        .as_deref(),
                    Some("name")
                );
                let writable = definitions.writable_instance_members(&item, &assigned)?;
                assert_eq!(
                    writable.get("utils.labeled.key-name"),
                    Some(&ValueType::String)
                );
                assert!(!writable.contains_key("utils.li.index"));
                let rules = definitions.property_expressions(&item, &assigned)?;
                assert_eq!(
                    rules.get("utils.li.index"),
                    Some(&PropertyExpression::Formula("listPosition(node)".into()))
                );
                assert!(matches!(
                    rules.get("utils.labeled.key-value"),
                    Some(PropertyExpression::Formula(_))
                ));
                let fields = Fields::from([
                    ("tags".into(), FieldValue::Texts(assigned.to_vec())),
                    ("utils.li.index".into(), FieldValue::Integer(42)),
                ]);
                assert!(definitions.assignment(&fields).is_err());
            }
        }
        Ok(())
    }

    #[test]
    fn project_tags_can_supply_a_template_and_a_formula() -> Result<(), Box<dyn std::error::Error>>
    {
        let text = r#"schema: 1
formats: {}
tag-definitions:
  badge:
    properties: {summary: string}
    computed:
      badge.summary: {formula: "node.kind"}
    fields: {system.node.label: "[$summary]"}
"#;
        let mut definitions = Config::from_yaml(text)?.tag_definitions;
        definitions.resolve_formats(Default::default(), Default::default())?;
        let tags = vec!["badge".into()];
        let sources = definitions.presentation_sources("system.node", &tags)?;
        assert_eq!(
            sources.formula_origin("badge.summary"),
            FormulaOrigin::Computed
        );
        assert_eq!(
            definitions
                .prototype_value("system.node", &tags, "system.node.label")
                .as_deref(),
            Some("[$summary]")
        );
        assert_eq!(
            definitions
                .property_expressions("system.node", &tags)?
                .get("badge.summary"),
            Some(&PropertyExpression::Formula("node.kind".into()))
        );
        let invalid = text.replace("badge.summary:", "badge.unknown:");
        assert!(Config::from_yaml(&invalid).is_err());
        Ok(())
    }

    #[test]
    fn conditional_templates_accept_string_overrides_and_require_string_declarations()
    -> Result<(), Box<dyn std::error::Error>> {
        let config = r#"schema: 1
tag-definitions:
  badge:
    properties: {caption: string}
    computed:
      badge.caption: {conditional-template: {when: "node.kind == 'heading'", template: "$label!"}}
"#;
        let definitions = Config::from_yaml(config)?.tag_definitions;
        assert!(definitions.has_property_formulas());
        let sources = definitions.presentation_sources("badge", &[])?;
        assert_eq!(
            sources.for_field("badge.caption", None),
            Some((
                PropertyExpression::ConditionalTemplate {
                    when: "node.kind == 'heading'".into(),
                    template: "$label!".into()
                },
                Some("badge")
            ))
        );
        assert_eq!(
            sources.for_field("badge.caption", Some("custom $name")),
            Some((PropertyExpression::Template("custom $name".into()), None))
        );
        assert!(Config::from_yaml(&config.replace("caption: string", "caption: integer")).is_err());
        assert!(Config::from_yaml(&config.replace("when:", "unless:")).is_err());
        Ok(())
    }

    #[test]
    fn cached_list_tags_round_trip_and_conflicts_are_rejected()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut tags = BTreeMap::new();
        TagDefinitions::load_list_tags(&mut tags)?;
        TagDefinitions::load_list_tags(&mut tags)?;
        let encoded = serde_saphyr::to_string(&tags)?;
        // The catalog attaches provider metadata after loading a package from cache.
        for declaration in tags.values_mut() {
            declaration.format_plugin = None;
        }
        assert_eq!(
            serde_saphyr::from_str::<BTreeMap<String, FormatTag>>(&encoded)?,
            tags
        );
        tags.insert("utils.li".into(), FormatTag::default());
        assert!(TagDefinitions::load_list_tags(&mut tags).is_err());
        Ok(())
    }
}
