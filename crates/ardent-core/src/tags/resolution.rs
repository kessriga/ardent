//! Typed facts shared by property calculations, rules, editors and requirement checks.
use super::{
    ActionVerb, AssignmentError, Calculation, Contribution, PropertyDefinition, PrototypeEdges,
    RequiredValueError, Source, TagDefinitions, ValueType,
};
use crate::project_tags::TagResults;
use crate::view::FieldValue;
use std::collections::BTreeSet;

/// A missing contribution inherits. A clear masks replacement. A successful absent result is distinct from a failure.
#[derive(Clone, Debug)]
pub struct ResolvedProperty {
    pub local: Option<Contribution<FieldValue>>,
    pub calculation: Option<Calculation>,
    /// The successful formula read this property's local, replacement or union value.
    pub read_contribution: bool,
    pub effective: ResultValue,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Origin<'a> {
    pub declaration: String,
    pub via: String,
    pub sources: Vec<Source<'a>>,
}

/// A tag contributes through its own prototype route. A node contributes after its prototypes.
#[derive(Clone, Copy)]
pub enum PropertyReceiver<'a> {
    Tag(&'a str),
    Node {
        path: &'a str,
        base: &'a str,
        tags: &'a [String],
    },
}

impl<'a> PropertyReceiver<'a> {
    pub(super) fn prototypes(self) -> (&'a str, &'a [String]) {
        match self {
            Self::Tag(id) => (id, &[]),
            Self::Node { base, tags, .. } => (base, tags),
        }
    }
}

type ResultValue = Result<Option<FieldValue>, RequiredValueError>;

impl FieldValue {
    /// Empty text and empty lists cannot satisfy a requirement. Zero and false can.
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Text(text) => text.is_empty(),
            Self::Texts(list) => list.is_empty(),
            Self::Values(list) => list.is_empty(),
            _ => false,
        }
    }
}

impl ResolvedProperty {
    pub fn required(&self) -> Result<&FieldValue, RequiredValueError> {
        let value = self
            .effective
            .as_ref()
            .map_err(Clone::clone)?
            .as_ref()
            .ok_or(RequiredValueError::Missing)?;
        if value.is_empty() {
            Err(RequiredValueError::Missing)
        } else {
            Ok(value)
        }
    }

    pub fn contribution(&self) -> Option<Option<FieldValue>> {
        self.local.as_ref().map(|input| match input {
            Contribution::Set(value) => Some(value.clone()),
            Contribution::Clear => None,
        })
    }

    pub fn from_text(kind: ValueType, text: Option<&str>) -> ResultValue {
        text.map(|s| {
            kind.parse(s).ok_or_else(|| {
                RequiredValueError::Invalid(format!("expected {}", kind.type_name()))
            })
        })
        .transpose()
    }
}

/// Inputs available before evaluating a custom formula. An outer None means no binding,
/// while Some(None) masks an inherited replacement.
#[derive(Default)]
pub struct PropertyBinding<'a> {
    /// An entry-local or already resolved declaration. Otherwise the catalog supplies it.
    pub definition: Option<&'a PropertyDefinition>,
    pub local: Option<Option<FieldValue>>,
    pub child_default: Option<&'a Option<FieldValue>>,
    pub supplied: Option<&'a str>,
}

impl TagDefinitions {
    /// Resolve a stored, inherited or provider-supplied property without converting typed inputs to text.
    pub fn resolve_property(
        &self,
        base: &str,
        tags: &[String],
        key: &str,
        input: PropertyBinding<'_>,
    ) -> ResolvedProperty {
        let effective = self.bound_value(base, tags, key, &input);
        ResolvedProperty {
            local: input
                .local
                .map(|v| v.map_or(Contribution::Clear, Contribution::Set)),
            effective,
            calculation: None,
            read_contribution: false,
        }
    }

    fn bound_value(
        &self,
        base: &str,
        tags: &[String],
        key: &str,
        input: &PropertyBinding<'_>,
    ) -> ResultValue {
        // Declared children and membership are independent of existing children and action grants.
        let members = match key {
            "system.tag.children" => Some(
                self.required_children(base, tags)
                    .map(|names| names.into_iter().map(str::to_owned).collect()),
            ),
            "system.tag.actions" => Some(self.action_members(base, tags)),
            _ => None,
        };
        if let Some(members) = members {
            return members
                .map(|names| Some(FieldValue::Texts(names)))
                .map_err(|e| RequiredValueError::Invalid(e.to_string()));
        }
        let declared = match input.definition {
            None => self.declared_property_definition(key),
            Some(_) => None,
        };
        let definition = input.definition.or(declared.as_ref());
        let kind = definition
            .and_then(PropertyDefinition::kind)
            .unwrap_or(ValueType::String);
        let permitted = |value: &FieldValue| definition.is_none_or(|def| def.permits(self, value));
        let invalid = || RequiredValueError::Invalid(format!("expected a permitted {kind} value"));
        let local = input.local.as_ref();
        let formula = definition.and_then(|def| self.formula(def));
        // A list formula can read the union even when a local value masks replacement.
        let can_union =
            kind.item_type().is_some() && formula.is_some_and(|f| f != super::formula::REPLACE);
        let child = input.child_default.filter(|_| local.is_none() || can_union);
        let contributions = child.into_iter().chain(local).flatten();
        if definition.is_some()
            && contributions
                .clone()
                .any(|value| kind.display(value).is_none() || !permitted(value))
        {
            return Err(invalid());
        }
        if can_union && formula == Some(super::formula::UNION) {
            return Ok(self.union_value(base, tags, key, kind, contributions));
        }
        if let Some(value) = local.or(child) {
            // An empty template suppresses any inherited label expression.
            return Ok(value.clone().or_else(|| {
                (key == "system.node.label").then(|| FieldValue::Text(String::new()))
            }));
        }
        if let Some(text) = input.supplied {
            if kind.choice_kind() == ValueType::Tag
                || definition.is_some_and(|def| def.choices.allowed().is_some())
            {
                return kind
                    .parse(text)
                    .filter(permitted)
                    .map(Some)
                    .ok_or_else(invalid);
            }
            return ResolvedProperty::from_text(kind, Some(text));
        }
        if self.property_view(key).is_some() {
            return Ok(None);
        }
        self.inherited_field(base, tags, key, definition)
            .map(|value| permitted(&value).then_some(value).ok_or_else(invalid))
            .transpose()
    }

    /// Look up a tag with the same value and absence semantics as a resolved node.
    pub fn resolve_tag_property(
        &self,
        results: &TagResults,
        id: &str,
        key: &str,
    ) -> ResolvedProperty {
        results
            .get(id)
            .and_then(|fields| fields.get(key))
            .cloned()
            .unwrap_or_else(|| self.tag_property(id, key))
    }

    pub(super) fn tag_property(&self, id: &str, key: &str) -> ResolvedProperty {
        let intrinsic = match key {
            "system.root.name" => Some(FieldValue::Text(id.into())),
            "system.root.tags" => Some(FieldValue::Texts(
                self.declared_tag_refs(id)
                    .map(|r| r.id().to_owned())
                    .collect(),
            )),
            "system.root.base" => self.prototype_type(id).map(|s| FieldValue::Text(s.into())),
            "system.root.description" => {
                self.tag_description(id).map(|s| FieldValue::Text(s.into()))
            }
            "system.tag.final" => Some(FieldValue::Flag(self.is_final(id))),
            "system.tag.color" => self
                .tag_color(id)
                .map(|color| FieldValue::Text(color.to_string())),
            _ => None,
        };
        if let Some(value) = intrinsic {
            return ResolvedProperty {
                local: (!matches!(&value, FieldValue::Texts(tags) if tags.is_empty()))
                    .then(|| Contribution::Set(value.clone())),
                effective: Ok(Some(value)),
                calculation: None,
                read_contribution: false,
            };
        }
        let local = self
            .local_tag_field_value(id, key)
            .map(|v| Some(v.value()))
            .or_else(|| {
                self.owned_empty_tag_fields(id)?
                    .contains(key)
                    .then_some(None)
            });
        let definition = self.declared_property_definition(key);
        // A tag is already part of its own prototype traversal, including its union contributions.
        let effective = match key {
            "system.property.formula" => Ok(self
                .inherited_expression(id)
                .map(|s| FieldValue::Text(s.into()))),
            _ => self.bound_value(
                id,
                &[],
                key,
                &PropertyBinding {
                    definition: definition.as_ref(),
                    local: if definition.as_ref().is_some_and(|def| self.uses_union(def)) {
                        None
                    } else {
                        local.clone()
                    },
                    ..Default::default()
                },
            ),
        };
        ResolvedProperty {
            local: local.map(|v| v.map_or(Contribution::Clear, Contribution::Set)),
            effective,
            calculation: None,
            read_contribution: false,
        }
    }

    fn action_members(&self, id: &str, tags: &[String]) -> Result<Vec<String>, AssignmentError> {
        let mut names = Vec::new();
        for verb in self.action_verbs(id, tags)? {
            if verb == ActionVerb::Workspace {
                for grant in self.action_declarations(id, tags)? {
                    if grant.verb == verb {
                        names.push(format!("@{}", grant.target));
                    }
                }
            } else {
                names.push(format!("@{}", verb.name("")));
            }
        }
        Ok(names)
    }

    /// Trace inputs only on demand. The order and first route are those of the model traversal.
    pub fn property_origin<'a>(
        &'a self,
        subject: PropertyReceiver<'a>,
        key: &str,
        property: &ResolvedProperty,
        child_default: Option<&'a str>,
    ) -> Origin<'a> {
        let (base, tags) = subject.prototypes();
        let receiver = match subject {
            PropertyReceiver::Tag(id) => id,
            PropertyReceiver::Node { path, .. } => path,
        };
        let owner = key.rsplit_once('.').map_or(key, |(owner, _)| owner);
        let roots = Some(base)
            .filter(|id| self.contains_tag(id))
            .into_iter()
            .chain(tags.iter().map(String::as_str));
        let routes = self
            .prototype_routes(roots, PrototypeEdges::Required)
            .unwrap_or_default();
        let via = routes
            .iter()
            .find(|route| route.owner == owner)
            .map_or(owner, |route| route.via);
        let mut origin = Origin {
            declaration: owner.into(),
            via: via.into(),
            sources: vec![],
        };
        if let Some(calculation) = property.calculation {
            origin.sources.push(Source::Calculated(calculation));
            return origin;
        }
        if key == "system.root.tags" {
            let mut remaining: BTreeSet<_> = tags.iter().map(String::as_str).collect();
            if let Some(Contribution::Set(FieldValue::Texts(authored))) = &property.local {
                origin.sources.push(Source::Entity(receiver));
                for tag in authored {
                    remaining.remove(tag.as_str());
                }
            }
            for route in routes {
                let before = remaining.len();
                for tag in self.instance_tags(route.owner) {
                    remaining.remove(tag);
                }
                if remaining.len() < before {
                    origin.sources.push(Source::Entity(route.owner));
                }
            }
            return origin;
        }
        if matches!(key, "system.tag.invariants" | "system.action.preconditions") {
            let action = (key == "system.action.preconditions").then_some(base);
            if let Ok(rules) = self.rules(base, tags, action) {
                origin
                    .sources
                    .extend(rules.into_iter().map(|rule| Source::Entity(rule.owner)));
                origin.sources.dedup();
            }
            return origin;
        }
        if key == "system.tag.requires" {
            if let Ok(requirements) = self.requirements(base, tags) {
                let owners: BTreeSet<_> = requirements.into_values().flatten().collect();
                origin.sources.extend(
                    routes
                        .into_iter()
                        .filter(|route| owners.contains(route.owner))
                        .map(|route| Source::Entity(route.owner)),
                );
            }
            return origin;
        }
        if matches!(
            key,
            "system.root.commands" | "system.tag.children" | "system.tag.actions"
        ) {
            for route in routes {
                let contributes = match key {
                    "system.root.commands" => self.commands_on(route.owner).next().is_some(),
                    "system.tag.children" => self.declared_children(route.owner).next().is_some(),
                    _ => {
                        let mut any = false;
                        self.declared_verbs(route.owner, |_| any = true);
                        any
                    }
                };
                if contributes {
                    origin.sources.push(Source::Entity(route.owner));
                }
            }
            return origin;
        }
        let definition = self.declared_property_definition(key);
        let formula = definition.as_ref().and_then(|d| self.formula(d));
        let union = definition.as_ref().is_some_and(|def| self.uses_union(def));
        if !union {
            if let Some(local) = &property.local {
                if matches!(local, Contribution::Set(_)) {
                    origin.sources.push(Source::Entity(receiver));
                }
                return origin;
            }
            if let Some(source) = child_default {
                origin.sources.push(Source::ChildDefault(source));
                return origin;
            }
            if key == "system.root.show-when-empty" {
                origin
                    .sources
                    .push(Source::Entity(self.visibility_from(base, tags).owner));
                return origin;
            }
        }
        if formula.is_some() {
            for route in routes {
                if let Some(input) = self.prototype_input(route.owner, key) {
                    if !union {
                        origin.sources.clear();
                    }
                    if matches!(input, Contribution::Set(_)) {
                        origin.sources.push(Source::Entity(route.owner));
                    }
                }
            }
        }
        if union && let Some(source) = child_default {
            origin.sources.push(Source::ChildDefault(source));
        }
        if union
            && let PropertyReceiver::Node { path, .. } = subject
            && matches!(property.local, Some(Contribution::Set(_)))
        {
            origin.sources.push(Source::Entity(path));
        }
        origin
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn required_is_independent_of_presence_and_failure() {
        for value in [
            FieldValue::Text(String::new()),
            FieldValue::Texts(vec![]),
            FieldValue::Values(vec![]),
            FieldValue::Integer(0),
            FieldValue::Flag(false),
        ] {
            let property = ResolvedProperty {
                calculation: None,
                read_contribution: false,
                local: None,
                effective: Ok(Some(value.clone())),
            };
            assert_eq!(
                property.required().is_ok(),
                matches!(value, FieldValue::Integer(0) | FieldValue::Flag(false))
            );
            assert_eq!(property.effective, Ok(Some(value)));
        }
        let mut property = ResolvedProperty {
            calculation: None,
            read_contribution: false,
            local: None,
            effective: Ok(None),
        };
        assert_eq!(property.required(), Err(RequiredValueError::Missing));
        let error = RequiredValueError::Invalid("provider failed".into());
        property.effective = Err(error.clone());
        assert_eq!(property.required(), Err(error));
    }

    #[test]
    fn declared_tag_metadata_has_a_local_source() -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  parent: {}
  flag: {}
  review: {base: parent, tags: [flag], description: Review, final: true, color: '#334455'}
"#,
        )?
        .tag_definitions;
        for key in [
            "system.root.name",
            "system.root.base",
            "system.root.tags",
            "system.root.description",
            "system.tag.final",
            "system.tag.color",
        ] {
            let property = defs.resolve_tag_property(&Default::default(), "review", key);
            assert_eq!(
                property.contribution(),
                Some(Some(property.required()?.clone())),
                "{key}"
            );
            let origin =
                defs.property_origin(PropertyReceiver::Tag("review"), key, &property, None);
            assert_eq!(origin.sources, [Source::Entity("review")], "{key}");
        }
        Ok(())
    }

    #[test]
    fn origins_preserve_routes_defaults_and_contributions() -> Result<(), Box<dyn std::error::Error>>
    {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  base:
    properties:
      priority: integer
      labels: {type: list<string>, formula: 'union(this)'}
    fields: {base.priority: 5, base.labels: [a]}
    requires: [base.priority]
    invariants:
      - {name: positive, formula: 'entity.properties.priority > 0', message: Expected positive}
      - {name: small, formula: 'entity.properties.priority < 10', message: Expected small}
    children: [note]
    child-defaults: {note: {base.priority: 3}}
  review:
    tags: [base]
    fields: {base.labels: [a,b]}
"#,
        )?
        .tag_definitions;
        let tags = vec!["review".to_owned()];
        let origin = |key, local, default| {
            let property = ResolvedProperty {
                calculation: None,
                read_contribution: false,
                local,
                effective: Ok(None),
            };
            defs.property_origin(
                PropertyReceiver::Node {
                    base: "system.node",
                    tags: &tags,
                    path: "node",
                },
                key,
                &property,
                default,
            )
        };
        let inherited = origin("base.priority", None, None);
        assert_eq!(inherited.declaration, "base");
        assert_eq!(inherited.via, "review");
        assert_eq!(inherited.sources, [Source::Entity("base")]);
        for key in ["system.tag.children", "system.tag.invariants"] {
            assert_eq!(origin(key, None, None).sources, [Source::Entity("base")]);
        }
        assert_eq!(
            origin("system.tag.requires", None, None).sources,
            [Source::Entity("system.root"), Source::Entity("base")]
        );
        assert_eq!(
            origin("system.tag.actions", None, None).sources,
            [Source::Entity("system.tag"), Source::Entity("system.node")]
        );
        assert!(
            origin("base.priority", Some(Contribution::Clear), None)
                .sources
                .is_empty()
        );
        assert_eq!(origin("base.priority", None, None), inherited);
        assert_eq!(
            origin(
                "base.priority",
                Some(Contribution::Set(FieldValue::Integer(4))),
                None
            )
            .sources,
            [Source::Entity("node")]
        );
        let fields = defs
            .named_defaults("review", &[])?
            .for_child(&defs, "note", "system.node", &tags)
            .expect("applicable named defaults");
        let default = fields.get("base.priority").expect("inherited priority");
        assert_eq!(default.value, Some(FieldValue::Integer(3)));
        assert_eq!(
            origin("base.priority", None, Some(&default.owner)).sources,
            [Source::ChildDefault("base")]
        );
        let local = FieldValue::Texts(vec!["b".into(), "c".into()]);
        for (tag, sources) in [
            ("base", vec![Source::Entity("base")]),
            (
                "review",
                vec![Source::Entity("base"), Source::Entity("review")],
            ),
        ] {
            let property = defs.resolve_tag_property(&Default::default(), tag, "base.labels");
            let trace =
                defs.property_origin(PropertyReceiver::Tag(tag), "base.labels", &property, None);
            assert_eq!(trace.sources, sources);
        }
        let union = defs.union_value(
            "system.node",
            &tags,
            "base.labels",
            ValueType::StringList,
            Some(&local),
        );
        assert_eq!(
            union,
            Some(FieldValue::Texts(vec!["a".into(), "b".into(), "c".into()]))
        );
        assert_eq!(
            origin("base.labels", Some(Contribution::Set(local)), None).sources,
            [
                Source::Entity("base"),
                Source::Entity("review"),
                Source::Entity("node")
            ]
        );
        assert_eq!(
            origin(
                "base.labels",
                Some(Contribution::Clear),
                Some(&default.owner)
            )
            .sources,
            [
                Source::Entity("base"),
                Source::Entity("review"),
                Source::ChildDefault("base")
            ]
        );
        Ok(())
    }
}
