use crate::ChildDefault;
use crate::predicates::Failures;
use ardent_core::outline::Outline;
use ardent_core::tags::{
    Calculation, Members, Origin, PropertyBinding, PropertyDefinition, PropertyExpression,
    PropertyReceiver, RequiredValueError, ResolvedProperty, TagDefinitions, ValueType, local,
};
use ardent_core::view::FieldValue;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub type Slot = (usize, usize);
pub type ProviderFields = BTreeMap<String, BTreeMap<String, BTreeMap<String, String>>>;
pub type Values = BTreeMap<Slot, ResolvedProperty>;

pub(crate) type ReferenceReads = BTreeMap<Slot, BTreeSet<Arc<str>>>;

/// A revision of an outline and its qualified bindings. Slots preserve the identity of repeated entries.
/// Bind supplied facts, then call [`crate::Rules::resolve`] once for this revision.
pub struct ResolvedFile {
    pub outline: Outline,
    pub tag_definitions: TagDefinitions,
    pub tags: BTreeMap<usize, Vec<String>>,
    pub local_members: BTreeMap<String, (usize, Members)>,
    pub declarations: BTreeMap<Slot, String>,
    pub view_declarations: BTreeMap<String, String>,
    pub property_definitions: BTreeMap<String, PropertyDefinition>,
    pub expressions: BTreeMap<Slot, PropertyExpression>,
    /// A target in another file can change a calculation without changing this file.
    pub checked_references: bool,
    pub(crate) reference_reads: ReferenceReads,
    pub requirement_errors: BTreeMap<Slot, RequiredValueError>,
    pub(crate) requirements: Vec<Arc<BTreeSet<String>>>,
    pub invariant_failures: Failures,
    pub diagnostics: Vec<String>,
    pub provider_fields: ProviderFields,
    pub(crate) values: Values,
    pub child_defaults: BTreeMap<Slot, ChildDefault>,
    pub unions: Vec<Slot>,
}

impl ResolvedFile {
    pub fn new(
        outline: Outline,
        tag_definitions: TagDefinitions,
        tags: BTreeMap<usize, Vec<String>>,
    ) -> Self {
        Self {
            outline,
            tag_definitions,
            tags,
            local_members: BTreeMap::new(),
            declarations: BTreeMap::new(),
            view_declarations: BTreeMap::new(),
            property_definitions: BTreeMap::new(),
            expressions: BTreeMap::new(),
            checked_references: false,
            reference_reads: ReferenceReads::new(),
            requirement_errors: BTreeMap::new(),
            requirements: Vec::new(),
            invariant_failures: BTreeMap::new(),
            diagnostics: Vec::new(),
            provider_fields: BTreeMap::new(),
            values: BTreeMap::new(),
            child_defaults: BTreeMap::new(),
            unions: Vec::new(),
        }
    }

    /// A supplied empty string is Some(""). Omission and an explicit clear have different inheritance semantics.
    pub fn bind(
        &mut self,
        slot: Slot,
        id: String,
        local: Option<Option<FieldValue>>,
        supplied: Option<&str>,
    ) {
        let key = self.view_declarations.get(&id).unwrap_or(&id);
        if !self.property_definitions.contains_key(key)
            && let Some(def) = self.tag_definitions.declared_property_definition(key)
        {
            self.property_definitions.insert(key.clone(), def);
        }
        let definition = self.property_definitions.get(key);
        let base = self
            .outline
            .nodes
            .get(slot.0)
            .map_or("", |node| node.type_tag.as_str());
        let assigned = self.tags.get(&slot.0);
        if definition.is_some_and(|def| self.tag_definitions.uses_union(def)) {
            self.unions.push(slot);
        }
        let mut property = self.tag_definitions.resolve_property(
            base,
            assigned.map_or(&[][..], Vec::as_slice),
            key,
            PropertyBinding {
                definition,
                local,
                supplied,
                child_default: self.child_defaults.get(&slot).map(|d| &d.value),
            },
        );
        if key == "system.root.tags"
            && let Some(tags) = assigned
        {
            property.effective = Ok(Some(FieldValue::Texts(tags.clone())));
        }
        let provided = supplied.is_some()
            && (self.view_declarations.contains_key(&id)
                || self.tag_definitions.property_view(key).is_some()
                || (key != "system.root.tags"
                    && self.outline.nodes.get(slot.0).is_some_and(|node| {
                        self.tag_definitions.is_format_member(&node.type_tag, key)
                    })));
        property.calculation = provided.then_some(Calculation::Provider);
        self.values.insert(slot, property);
        self.declarations.insert(slot, id);
    }

    pub fn at(&self, slot: Slot) -> Option<&ResolvedProperty> {
        self.values.get(&slot)
    }

    /// Requirements from the base and ordered tags. Entry-local requirements stay on their view entry.
    pub fn required_keys(&self, node: usize) -> Option<&BTreeSet<String>> {
        self.requirements.get(node).map(AsRef::as_ref)
    }

    pub fn key(&self, slot: Slot) -> Option<&str> {
        let id = self.declarations.get(&slot)?;
        Some(self.view_declarations.get(id).unwrap_or(id))
    }

    /// Resolve a qualified declaration or a single stored entry. Multiple suppliers cannot satisfy a typed read.
    pub fn property(
        &self,
        node: usize,
        key: &str,
    ) -> Result<Option<&ResolvedProperty>, RequiredValueError> {
        Ok(self
            .property_slot(node, key)?
            .and_then(|slot| self.at(slot)))
    }

    // Extend the author's short names only with explicit self references for this receiver.
    pub(super) fn receiver_scope(
        &self,
        index: usize,
        mut scope: Arc<BTreeMap<String, String>>,
    ) -> Arc<BTreeMap<String, String>> {
        for (_, id) in self.declarations.range((index, 0)..=(index, usize::MAX)) {
            if let Some((_, name)) = local::parts(id) {
                Arc::make_mut(&mut scope).insert(local::key(name), id.clone());
            } else if local::name(id).is_some() {
                Arc::make_mut(&mut scope).insert(id.clone(), id.clone());
            }
        }
        scope
    }

    pub fn property_slot(
        &self,
        node: usize,
        key: &str,
    ) -> Result<Option<Slot>, RequiredValueError> {
        let mut found = self
            .declarations
            .range((node, 0)..=(node, usize::MAX))
            .filter_map(|(&slot, id)| {
                let declared = self.key(slot)?;
                let local = local::name(key).is_some_and(|name| {
                    local::parts(declared).is_some_and(|(_, field)| field == name)
                });
                (declared == key || id == key || local).then_some(slot)
            });
        let first = found.next();
        if found.next().is_some() {
            return Err(RequiredValueError::Invalid(format!(
                "{key}: ambiguous property, multiple supplying entries"
            )));
        }
        Ok(first)
    }

    pub(crate) fn receiver(&self, index: usize) -> Option<PropertyReceiver<'_>> {
        let node = self.outline.nodes.get(index)?;
        Some(PropertyReceiver::Node {
            path: &node.path,
            base: &node.type_tag,
            tags: self.tags.get(&index).map_or(&[], Vec::as_slice),
        })
    }

    pub fn origin(&self, slot: Slot) -> Option<Origin<'_>> {
        Some(self.tag_definitions.property_origin(
            self.receiver(slot.0)?,
            self.key(slot)?,
            self.at(slot)?,
            self.child_defaults.get(&slot).map(|d| d.owner.as_str()),
        ))
    }

    pub(crate) fn kind(&self, slot: Slot) -> ValueType {
        self.key(slot)
            .and_then(|key| self.property_definitions.get(key))
            .and_then(PropertyDefinition::kind)
            .unwrap_or(ValueType::String)
    }

    pub fn text(&self, slot: Slot) -> Option<String> {
        let value = self.at(slot)?.effective.as_ref().ok()?.as_ref()?;
        self.kind(slot).display(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Rules,
        predicates::{self, ReceiverInputs},
    };
    use ardent_core::config::Config;
    use ardent_core::outline::ScannedNode;
    use ardent_core::project_tags::TagDraft;
    use ardent_core::tags::{FormatTag, MemberDefinition, Source};

    #[test]
    fn creation_and_inspection_require_the_same_inherited_members()
    -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    children: [approval]
    properties: {score: integer}
    fields: {review.score: 0}
    requires: [system.tag.children, system.tag.actions, system.tag.invariants, review.score]
    invariants:
      - {name: valid, formula: 'true', message: Expected}
  existing: {base: review}
"#,
        )?
        .tag_definitions;
        let mut draft = TagDraft::new("newitem".into());
        draft.type_tag = "review".into();
        assert!(draft.resolve(&defs)?.fields().is_empty());
        let mut outline = Outline::build("test", "notes", b"", &[]);
        outline.nodes[0].type_tag = draft.type_tag;
        let mut file = ResolvedFile::new(outline, defs.clone(), BTreeMap::new());
        for (row, key) in [
            "system.tag.children",
            "system.tag.actions",
            "system.tag.invariants",
            "system.tag.requires",
            "review.score",
        ]
        .into_iter()
        .enumerate()
        {
            file.bind((0, row), key.into(), None, None);
            let tag = defs.resolve_tag_property(&Default::default(), "existing", key);
            let instance = file.at((0, row)).ok_or("missing binding")?;
            let direct = defs.resolve_property("review", &[], key, PropertyBinding::default());
            assert_eq!(direct.required()?, instance.required()?, "{key}");
            assert_eq!(tag.required()?, instance.required()?, "{key}");
            assert_eq!(
                defs.prototype_field_value("review", &[], key),
                tag.effective?
            );
            assert_eq!(
                defs.prototype_value("review", &[], key),
                defs.tag_property_value("existing", key)
            );
        }
        Ok(())
    }

    #[test]
    fn file_checks_leave_project_formulas_to_the_catalog() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut programs = Rules::default();
        for score in [1, 2] {
            let defs = Config::from_yaml(&format!(
                "schema: 1\ntag-definitions:\n  review:\n    properties:\n      score: {{type: integer, formula: '{score}'}}\n"
            ))?.tag_definitions;
            let mut file = ResolvedFile::new(
                Outline::build("test", "notes", b"", &[]),
                defs,
                BTreeMap::new(),
            );
            programs.resolve(&mut file, &mut ReceiverInputs::default())?;
            assert!(
                !programs
                    .programs
                    .keys()
                    .any(|key| key.text == score.to_string())
            );
            let tags = programs.resolve_tags(&file.tag_definitions);
            assert_eq!(
                tags["review"]["review.score"].required()?,
                &FieldValue::Integer(score)
            );
        }
        Ok(())
    }

    #[test]
    fn dynamic_reads_wait_for_selected_keys_and_enumeration_waits_for_peers()
    -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(r#"schema: 1
tag-definitions:
  review:
    properties:
      pick: string
      input: integer
      seen:
        type: boolean
        formula: >-
          node.properties.pick == "enumerate"
          ? node.properties.exists(k, k == "target") && node.properties.size() == 6 &&
            !node.properties.exists(k, k == "seen" || k == "review.seen")
          : node.properties.pick in node.properties
      target: {type: integer, formula: 'node.properties[node.properties.pick == "missing" ? "other" : "input"]'}
    fields: {review.input: 3}
"#)?.tag_definitions;
        let mut rules = Rules::default();
        for order in [["seen", "target"], ["target", "seen"]] {
            for pick in ["target", "missing", "seen", "enumerate"] {
                let mut file = ResolvedFile::new(
                    Outline::build("test", "notes", b"", &[]),
                    defs.clone(),
                    BTreeMap::from([(0, vec!["review".into()])]),
                );
                file.bind((0, 0), "review.pick".into(), None, Some(pick));
                for (row, name) in order.into_iter().chain(["input"]).enumerate() {
                    file.bind((0, row + 1), format!("review.{name}"), None, None);
                }
                rules.resolve(&mut file, &mut ReceiverInputs::default())?;
                let seen = file.property(0, "review.seen")?.ok_or("missing seen")?;
                if pick == "seen" {
                    assert!(
                        seen.required()
                            .expect_err("cycle")
                            .to_string()
                            .contains("cyclic")
                    );
                } else {
                    assert_eq!(
                        seen.required()?,
                        &FieldValue::Flag(pick != "missing"),
                        "{pick} {order:?}"
                    );
                }
            }
        }
        Ok(())
    }

    #[test]
    fn map_equality_waits_for_peers_and_omits_the_current_formula()
    -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      same:
        type: boolean
        formula: >-
          [{"score":3, "review.score":3}] == [node.properties] &&
          node.properties in [{"score":3, "review.score":3}] &&
          node.properties.size() == 2 &&
          node.properties == {"score":3, "review.score":3} &&
          {"score":3, "review.score":3} == node.properties
      score:
        type: integer
        formula: >-
          [] != [node.properties] && node.properties != null &&
          [null] != [node.properties] && [node.properties] != [null] ? 3 : 0
"#,
        )?
        .tag_definitions;
        let mut rules = Rules::default();
        for order in [["same", "score"], ["score", "same"]] {
            let mut file = ResolvedFile::new(
                Outline::build("test", "notes", b"", &[]),
                defs.clone(),
                [(0, vec!["review".into()])].into(),
            );
            for (row, key) in order.into_iter().enumerate() {
                file.bind((0, row), format!("review.{key}"), None, None);
            }
            rules.resolve(&mut file, &mut ReceiverInputs::default())?;
            let same = file.property(0, "review.same")?.ok_or("missing result")?;
            assert_eq!(same.required()?, &FieldValue::Flag(true), "{order:?}");
        }
        Ok(())
    }

    #[test]
    fn enumeration_resumes_after_an_unrelated_cycle() -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      good: {type: integer, formula: '42'}
      broken: {type: integer, formula: 'node.properties.other'}
      other: {type: integer, formula: 'node.properties.broken'}
      seen: {type: boolean, formula: 'node.properties.exists(k, k == "good")'}
"#,
        )?
        .tag_definitions;
        let mut rules = Rules::default();
        for order in [["seen", "broken", "other"], ["other", "broken", "seen"]] {
            let mut file = ResolvedFile::new(
                Outline::build("test", "notes", b"", &[]),
                defs.clone(),
                BTreeMap::from([(0, vec!["review".into()])]),
            );
            for (row, name) in order.into_iter().chain(["good"]).enumerate() {
                file.bind((0, row), format!("review.{name}"), None, None);
            }
            rules.resolve(&mut file, &mut ReceiverInputs::default())?;
            for key in ["review.broken", "review.other"] {
                let failure = file
                    .property(0, key)?
                    .ok_or("missing cycle")?
                    .required()
                    .expect_err("cycle");
                assert!(failure.to_string().contains("cyclic"), "{failure}");
            }
            let seen = file.property(0, "review.seen")?.ok_or("missing seen")?;
            assert_eq!(seen.required()?, &FieldValue::Flag(true));
        }
        Ok(())
    }

    #[test]
    fn invariant_diagnostics_track_the_receiver_and_clear_after_repair()
    -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties: {score: integer}
    invariants:
      - {name: valid, formula: 'node.properties.score > 0', message: Expected a positive score}
"#,
        )?
        .tag_definitions;
        let mut rules = Rules::default();
        let mut failures = |index, score| -> Result<_, String> {
            let mut outline = Outline::build("test", "notes", b"", &[]);
            if index == 1 {
                outline.nodes.push(outline.nodes[0].clone());
                outline.nodes[0].path = "other".into();
            }
            let mut file = ResolvedFile::new(
                outline,
                defs.clone(),
                [(index, vec!["review".into()])].into(),
            );
            file.bind(
                (index, 0),
                "review.score".into(),
                Some(Some(FieldValue::Integer(score))),
                None,
            );
            rules.resolve(&mut file, &mut ReceiverInputs::default())?;
            Ok(file.invariant_failures)
        };
        let original = failures(1, -1)?;
        assert_eq!(original.len(), 1);
        assert_eq!(original, failures(0, -1)?);
        assert_eq!(original, failures(0, -2)?);
        assert!(failures(0, 1)?.is_empty());
        Ok(())
    }

    #[test]
    fn typed_and_indexed_integer_reads_agree_across_the_signed_boundary()
    -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      x: integer
      typed: {type: boolean, formula: "node.properties.x >= 9223372036854775808u"}
      indexed: {type: boolean, formula: "node.properties['x'] >= 9223372036854775808u"}
      reverse: {type: boolean, formula: "9223372036854775808.0 <= node.properties.x"}
"#,
        )?
        .tag_definitions;
        let mut rules = Rules::default();
        let boundary = 1u64 << 63;
        for n in [boundary - 1, boundary, boundary + 1] {
            let mut file = ResolvedFile::new(
                Outline::build("test", "notes", b"", &[]),
                defs.clone(),
                BTreeMap::from([(0, vec!["review".into()])]),
            );
            file.bind((0, 0), "review.x".into(), None, Some(&n.to_string()));
            for (i, key) in ["typed", "indexed", "reverse"].iter().enumerate() {
                file.bind((0, i + 1), format!("review.{key}"), None, None);
            }
            rules.resolve(&mut file, &mut ReceiverInputs::default())?;
            for row in 1..=3 {
                let result = file.at((0, row)).ok_or("missing calculation")?.required()?;
                assert_eq!(result, &FieldValue::Flag(n >= boundary), "{n}, row {row}");
            }
        }
        Ok(())
    }

    #[test]
    fn comparing_the_whole_contribution_sees_the_same_fields_on_tags_and_nodes()
    -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      score: {type: integer, formula: "this == {} ? 1 : 2"}
    fields: {review.score: 7}
"#,
        )?
        .tag_definitions;
        let mut rules = Rules::default();
        let tags = rules.resolve_tags(&defs);
        assert_eq!(
            defs.resolve_tag_property(&tags, "review", "review.score")
                .required()?,
            &FieldValue::Integer(2)
        );
        let mut file = ResolvedFile::new(
            Outline::build("test", "notes", b"", &[]),
            defs,
            BTreeMap::from([(0, vec!["review".into()])]),
        );
        file.bind((0, 0), "review.score".into(), None, None);
        rules.resolve(&mut file, &mut ReceiverInputs::default())?;
        assert_eq!(file.text((0, 0)).as_deref(), Some("2"));
        Ok(())
    }

    #[test]
    fn a_string_literal_named_this_does_not_read_the_local_value()
    -> Result<(), Box<dyn std::error::Error>> {
        let large = "x".repeat(550_000);
        let defs = Config::from_yaml(&format!(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      note: {{type: string, formula: '"this"'}}
    fields: {{review.note: "{large}"}}
"#
        ))?
        .tag_definitions;
        let mut rules = Rules::default();
        let results = rules.resolve_tags(&defs);
        let expected = FieldValue::Text("this".into());
        assert_eq!(
            defs.resolve_tag_property(&results, "review", "review.note")
                .required()?,
            &expected
        );
        let mut file = ResolvedFile::new(
            Outline::build("test", "notes", b"", &[]),
            defs,
            BTreeMap::from([(0, vec!["review".into()])]),
        );
        file.bind(
            (0, 0),
            "review.note".into(),
            Some(Some(FieldValue::Text(large))),
            None,
        );
        rules.resolve(&mut file, &mut ReceiverInputs::default())?;
        assert_eq!(
            file.at((0, 0)).ok_or("missing note")?.required()?,
            &expected
        );
        Ok(())
    }

    #[test]
    fn large_inputs_fit_when_a_rule_uses_both_receiver_names()
    -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(r#"schema: 1
tag-definitions:
  review:
    properties:
      note: string
      summary: {type: string, formula: 'this.value.size() > 0 ? "set" : "empty"'}
    invariants:
      - {name: valid, formula: 'node.properties.summary == "set" && entity.properties.note.size() > 0', message: Expected note}
"#)?.tag_definitions;
        let mut file = ResolvedFile::new(
            Outline::build("test", "notes", b"", &[]),
            defs,
            BTreeMap::from([(0, vec!["review".into()])]),
        );
        for (i, key) in ["review.note", "review.summary"].into_iter().enumerate() {
            let text = "x".repeat(550_000);
            file.bind((0, i), key.into(), Some(Some(FieldValue::Text(text))), None);
        }
        Rules::default().resolve(&mut file, &mut ReceiverInputs::default())?;
        assert_eq!(
            file.at((0, 1)).ok_or("missing summary")?.required()?,
            &FieldValue::Text("set".into())
        );
        assert!(
            file.invariant_failures.is_empty(),
            "{:?}",
            file.invariant_failures
        );
        Ok(())
    }

    #[test]
    fn one_rule_receives_a_native_tag_or_node_with_effective_values()
    -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      score: {type: integer, formula: "this.value * 2"}
    fields: {review.score: 5}
    invariants:
      - name: receiver
        formula: >-
          type(entity) == ardent.Tag ?
          entity.qualified_name == "review" && entity.name == "review" && entity.properties.score == 10 :
          type(entity) == ardent.Node && entity.name == node.name && entity.properties.score == 8
        message: Wrong receiver
"#,
        )?
        .tag_definitions;
        let mut rules = Rules::default();
        let tags = rules.resolve_tags(&defs);
        let failures = predicates::check_tags(&defs, &tags, &mut rules)?;
        assert!(failures.is_empty(), "{failures:?}");
        let mut file = ResolvedFile::new(
            Outline::build("test", "notes", b"", &[]),
            defs,
            [(0, vec!["review".into()])].into(),
        );
        file.bind(
            (0, 0),
            "review.score".into(),
            Some(Some(FieldValue::Integer(4))),
            None,
        );
        rules.resolve(&mut file, &mut ReceiverInputs::default())?;
        assert!(file.invariant_failures.is_empty(), "{:?}", file.diagnostics);
        Ok(())
    }

    #[test]
    fn one_revision_resolves_tags_and_nodes_without_discovery()
    -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      priority: {type: integer, formula: "this.value * 2"}
      next: {type: integer, formula: "node.properties.priority + 1"}
    fields: {review.priority: 5}
    requires: [review.priority]
    invariants:
      - {name: doubled, formula: "node.properties.priority == 8", message: Wrong priority}
"#,
        )?
        .tag_definitions;
        let mut programs = Rules::default();
        let tags = programs.resolve_tags(&defs);
        let failures = predicates::check_tags(&defs, &tags, &mut programs)?;
        assert_eq!(failures.len(), 1);
        for order in [["priority", "next"], ["next", "priority"]] {
            let mut outline = Outline::build("test", "notes", b"", &[]);
            outline.nodes[0].type_tag = "system.node".into();
            let mut file = ResolvedFile::new(
                outline,
                defs.clone(),
                BTreeMap::from([(0, vec!["review".into()])]),
            );
            for (index, name) in order.iter().enumerate() {
                let key = format!("review.{name}");
                let def = defs
                    .declared_property_definition(&key)
                    .ok_or("missing definition")?;
                file.property_definitions.insert(key.clone(), def);
                let local = (*name == "priority").then_some(Some(FieldValue::Integer(4)));
                file.bind((0, index), key, local, (*name == "priority").then_some("4"));
            }
            Rules::default().resolve(&mut file, &mut ReceiverInputs::default())?;
            let tag = defs.resolve_tag_property(&tags, "review", "review.priority");
            assert_eq!(tag.required()?, &FieldValue::Integer(10));
            assert_eq!(tag.calculation, Some(Calculation::Formula));
            for index in 0..2 {
                assert_eq!(
                    file.origin((0, index)).ok_or("missing origin")?.sources,
                    [Source::Calculated(Calculation::Formula)]
                );
            }
            let node = file
                .property(0, "review.priority")?
                .ok_or("missing priority")?;
            assert_eq!(node.required()?, &FieldValue::Integer(8));
            assert_eq!(node.contribution(), Some(Some(FieldValue::Integer(4))));
            assert_eq!(
                file.property(0, "review.next")?
                    .ok_or("missing next")?
                    .required()?,
                &FieldValue::Integer(9)
            );
            assert!(file.invariant_failures.is_empty(), "{:?}", file.diagnostics);
            assert!(file.requirement_errors.is_empty());
        }
        Ok(())
    }

    #[test]
    fn requirements_follow_each_nodes_assigned_tags() -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review: {properties: {score: integer}}
  rated: {base: review, requires: [review.score]}
"#,
        )?
        .tag_definitions;
        let mut outline = Outline::build("test", "notes", b"", &[]);
        outline.nodes[0].type_tag = "system.node".into();
        let mut child = outline.nodes[0].clone();
        child.path.push_str("#Child");
        outline.nodes.push(child);
        let mut file = ResolvedFile::new(
            outline,
            defs,
            BTreeMap::from([(0, vec!["rated".into()]), (1, vec!["review".into()])]),
        );
        file.property_definitions.insert(
            "self:entry.local".into(),
            PropertyDefinition {
                required: true,
                ..PropertyDefinition::new(ValueType::String, false)
            },
        );
        for node in 0..2 {
            file.bind((node, 0), "review.score".into(), None, None);
        }
        file.bind((1, 1), "self:entry.local".into(), None, None);
        Rules::default().resolve(&mut file, &mut ReceiverInputs::default())?;
        assert!(
            file.required_keys(0)
                .ok_or("rated")?
                .contains("review.score")
        );
        assert!(
            !file
                .required_keys(1)
                .ok_or("review")?
                .contains("review.score")
        );
        assert_eq!(
            file.requirement_errors,
            BTreeMap::from([
                ((0, 0), RequiredValueError::Missing),
                ((1, 1), RequiredValueError::Missing)
            ])
        );
        Ok(())
    }

    #[test]
    fn reused_receiver_indexes_only_the_current_revision() -> Result<(), Box<dyn std::error::Error>>
    {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    invariants:
      - {name: empty, formula: "children.size() == 0", message: Has children}
"#,
        )?
        .tag_definitions;
        let child = ScannedNode {
            kind: "entry".into(),
            label: "First".into(),
            declared_name: true,
            range: 0..1,
            label_ranges: vec![],
            children: vec![],
        };
        let mut receiver = ReceiverInputs::default();
        let mut rules = Rules::default();
        for children in [vec![child], vec![]] {
            let mut outline = Outline::build("test", "notes", b"x", &children);
            outline.nodes[0].type_tag = "system.node".into();
            let mut file = ResolvedFile::new(
                outline,
                defs.clone(),
                BTreeMap::from([(0, vec!["review".into()])]),
            );
            rules.resolve(&mut file, &mut receiver)?;
            assert_eq!(
                file.invariant_failures.len(),
                children.len(),
                "{:?}",
                file.diagnostics
            );
        }
        Ok(())
    }

    #[test]
    fn assigned_tag_ids_are_independent_of_display_text() -> Result<(), RequiredValueError> {
        let ids = vec!["review".to_owned(), "second".to_owned()];
        let mut file = ResolvedFile::new(
            Outline::build("test", "notes", b"", &[]),
            TagDefinitions::default(),
            BTreeMap::from([(0, ids.clone())]),
        );
        for display in [Some("#review #second"), Some("Two tags"), None] {
            file.bind((0, 0), "system.root.tags".into(), None, display);
            let tags = file
                .property(0, "system.root.tags")?
                .ok_or(RequiredValueError::Missing)?;
            assert_eq!(tags.required()?, &FieldValue::Texts(ids.clone()));
        }
        Ok(())
    }

    #[test]
    fn typed_labels_override_display_text_and_clear_inherited_templates()
    -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            "schema: 1\ntag-definitions:\n  review:\n    computed:\n      system.node.label: {template: 'inherited $name'}\n",
        )?.tag_definitions;
        let slot = (0, 0);
        let value = |text: &str| Some(FieldValue::Text(text.into()));
        for (local, child, expected) in [
            (
                Some(value("local $name")),
                Some(value("child")),
                "local notes",
            ),
            (None, Some(value("child $name")), "child notes"),
            (Some(None), Some(value("child")), ""),
            (None, Some(None), ""),
        ] {
            for supplied in [None, Some("display")] {
                let mut outline = Outline::build("test", "notes", b"", &[]);
                outline.nodes[0].type_tag = "system.node".into();
                let mut file =
                    ResolvedFile::new(outline, defs.clone(), [(0, vec!["review".into()])].into());
                if let Some(value) = child.clone() {
                    file.child_defaults.insert(
                        slot,
                        ChildDefault {
                            owner: "parent".into(),
                            value,
                        },
                    );
                }
                file.bind(slot, "system.node.label".into(), local.clone(), supplied);
                Rules::default().resolve(&mut file, &mut ReceiverInputs::default())?;
                assert_eq!(
                    file.text(slot).as_deref(),
                    Some(expected),
                    "{local:?}, {child:?}, {supplied:?}"
                );
                assert_eq!(file.at(slot).ok_or("missing label")?.contribution(), local);
            }
        }
        Ok(())
    }

    #[test]
    fn omitted_and_restored_properties_inherit_but_a_clear_masks_the_value()
    -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review: {properties: {priority: integer}, fields: {review.priority: 5}}
"#,
        )?
        .tag_definitions;
        let mut outline = Outline::build("test", "notes", b"", &[]);
        outline.nodes[0].type_tag = "system.node".into();
        let mut file =
            ResolvedFile::new(outline, defs, BTreeMap::from([(0, vec!["review".into()])]));
        for (input, expected) in [
            (None, Some(5)),
            (Some(None), None),
            (Some(Some(FieldValue::Integer(0))), Some(0)),
            (None, Some(5)),
        ] {
            file.bind((0, 0), "review.priority".into(), input, None);
            let value = file
                .property(0, "review.priority")?
                .ok_or("missing binding")?;
            assert_eq!(value.effective, Ok(expected.map(FieldValue::Integer)));
        }
        Ok(())
    }

    #[test]
    fn tag_and_list_choices_follow_the_catalog_for_bindings_and_formulas()
    -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      route: tag
      routes: {type: list<tag>, allowed-values: []}
      invalid: {type: tag, formula: '"unknown"'}
      invalid-list: {type: list<tag>, formula: '["review", "unknown"]'}
      valid: {type: tag, formula: '"review"'}
      restricted: {type: tag, allowed-values: [review], formula: '"system.node"'}
      valid-list: {type: list<tag>, allowed-values: [review], formula: '["review"]'}
    requires: [review.invalid]
"#,
        )?
        .tag_definitions;
        let mut outline = Outline::build("test", "notes", b"", &[]);
        outline.nodes[0].type_tag = "system.node".into();
        let mut file =
            ResolvedFile::new(outline, defs, BTreeMap::from([(0, vec!["review".into()])]));
        file.bind(
            (0, 0),
            "review.route".into(),
            Some(Some(FieldValue::Text("unknown".into()))),
            None,
        );
        file.bind(
            (0, 1),
            "review.routes".into(),
            None,
            Some(r#"["review","unknown"]"#),
        );
        for (row, key) in [
            (2, "review.invalid"),
            (3, "review.invalid-list"),
            (4, "review.valid"),
            (5, "review.restricted"),
            (6, "review.valid-list"),
        ] {
            file.bind((0, row), key.into(), None, None);
        }
        Rules::default().resolve(&mut file, &mut ReceiverInputs::default())?;
        assert!(
            file.property_definitions["review.route"]
                .choices
                .allowed()
                .is_none()
        );
        for row in [0, 1, 2, 3, 5] {
            assert!(matches!(
                file.at((0, row)).ok_or("missing value")?.required(),
                Err(RequiredValueError::Invalid(_))
            ));
        }
        assert!(file.requirement_errors.contains_key(&(0, 2)));
        assert_eq!(file.text((0, 4)).as_deref(), Some("review"));
        assert_eq!(file.text((0, 6)).as_deref(), Some(r#"["review"]"#));
        let tag = &Rules::default().resolve_tags(&file.tag_definitions)["review"];
        assert!(tag["review.invalid"].effective.is_err());
        assert!(tag["review.invalid-list"].effective.is_err());
        assert!(tag["review.restricted"].effective.is_err());
        assert_eq!(
            tag["review.valid-list"].required()?,
            &FieldValue::Texts(vec!["review".into()])
        );
        assert_eq!(
            tag["review.valid"].required()?,
            &FieldValue::Text("review".into())
        );
        Ok(())
    }

    #[test]
    fn child_defaults_must_match_the_property_when_they_contribute()
    -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      score: {type: integer, allowed-values: [2, 4]}
      labels: {type: list<string>, allowed-values: [good], formula: "union(this)"}
    requires: [review.score]
"#,
        )?
        .tag_definitions;
        let mut outline = Outline::build("test", "notes", b"", &[]);
        outline.nodes[0].type_tag = "system.node".into();
        let mut file = ResolvedFile::new(outline, defs, [(0, vec!["review".into()])].into());
        let slot = (0, 0);
        let mut bind = |key: &str, child, local| {
            file.child_defaults.insert(
                slot,
                ChildDefault {
                    owner: "parent".into(),
                    value: Some(child),
                },
            );
            file.bind(slot, key.into(), local, None);
            file.at(slot).expect("bound property").effective.clone()
        };
        let score = "review.score";
        assert!(matches!(
            bind(score, FieldValue::Flag(false), None),
            Err(RequiredValueError::Invalid(_))
        ));
        let allowed = Some(FieldValue::Integer(4));
        assert_eq!(
            bind(score, FieldValue::Integer(4), None),
            Ok(allowed.clone())
        );
        assert_eq!(
            bind(score, FieldValue::Integer(3), Some(allowed.clone())),
            Ok(allowed)
        );
        assert_eq!(bind(score, FieldValue::Integer(3), Some(None)), Ok(None));
        assert!(matches!(
            bind(
                "review.labels",
                FieldValue::Texts(vec!["bad".into()]),
                Some(Some(FieldValue::Texts(vec!["good".into()])))
            ),
            Err(RequiredValueError::Invalid(_))
        ));
        assert!(matches!(
            bind(score, FieldValue::Integer(3), None),
            Err(RequiredValueError::Invalid(_))
        ));
        Rules::default().resolve(&mut file, &mut ReceiverInputs::default())?;
        assert_eq!(
            file.diagnostics,
            ["notes: review.score: expected a permitted Integer value"]
        );
        Ok(())
    }

    #[test]
    fn custom_replacement_uses_the_same_binding_as_the_builtin()
    -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      direct: {type: integer, formula: 'replace(this)'}
      copy: {type: integer, formula: 'this.value == null ? replace(this) : this.value'}
      scaled: {type: integer, formula: 'replace(this) * 1'}
      next: {type: integer, formula: 'node.properties.scaled + 1'}
    fields: {review.direct: 7, review.copy: 7, review.scaled: 7}
"#,
        )?
        .tag_definitions;
        let mut rules = Rules::default();
        for (local, supplied, expected) in [
            (None, Some("4"), Some(4)),
            (None, None, Some(7)),
            (Some(Some(FieldValue::Integer(3))), Some("4"), Some(3)),
            (Some(None), Some("4"), None),
        ] {
            let mut outline = Outline::build("test", "notes", b"", &[]);
            outline.nodes[0].type_tag = "system.node".into();
            let mut file =
                ResolvedFile::new(outline, defs.clone(), [(0, vec!["review".into()])].into());
            for (row, name) in ["direct", "copy", "scaled"].into_iter().enumerate() {
                file.bind((0, row), format!("review.{name}"), local.clone(), supplied);
            }
            file.bind((0, 3), "review.next".into(), None, None);
            rules.resolve(&mut file, &mut ReceiverInputs::default())?;
            for row in 0..2 {
                let property = file.at((0, row)).ok_or("missing value")?;
                assert_eq!(property.contribution(), local);
                assert_eq!(property.effective, Ok(expected.map(FieldValue::Integer)));
            }
            if let Some(value) = expected {
                assert_eq!(file.text((0, 2)), Some(value.to_string()));
                assert_eq!(file.text((0, 3)), Some((value + 1).to_string()));
            } else {
                assert!(file.at((0, 2)).ok_or("scaled")?.effective.is_err());
            }
        }
        Ok(())
    }

    #[test]
    fn a_source_failure_only_reaches_reads_that_need_the_provider()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      score: integer
      note: string
      next: {type: integer, formula: 'node.properties["review.score"] + 1'}
      optional: {type: boolean, formula: '!has(node.properties.note)'}
      guard: {type: boolean, formula: '!has(node.properties.rate)'}
      unknown: {type: boolean, formula: '!has(node.properties.unlisted)'}
      count: {type: integer, formula: 'size(node.properties)'}
    invariants:
      - {name: valid, formula: 'node.properties.next == 5', message: Wrong score}
"#,
        )?
        .tag_definitions;
        let format = FormatTag {
            properties: [("rate".into(), MemberDefinition::Type(ValueType::Integer))]
                .into_iter()
                .collect(),
            ..FormatTag::default()
        };
        defs.extend_format_metadata([("demo.item".into(), format)].into());
        let mut outline = Outline::build("demo", "notes", b"", &[]);
        outline.nodes[0].type_tag = "demo.item".into();
        let mut file = ResolvedFile::new(outline, defs, [(0, vec!["review".into()])].into());
        file.bind(
            (0, 0),
            "review.score".into(),
            Some(Some(FieldValue::Integer(4))),
            None,
        );
        for (row, key) in [
            "review.note",
            "review.next",
            "review.optional",
            "demo.item.rate",
            "review.guard",
            "review.unknown",
            "review.count",
        ]
        .into_iter()
        .enumerate()
        {
            file.bind((0, row + 1), key.into(), None, None);
        }
        let mut receiver = ReceiverInputs {
            source_error: Some("scanner failed".into()),
            ..Default::default()
        };
        Rules::default().resolve(&mut file, &mut receiver)?;
        assert_eq!(file.text((0, 2)).as_deref(), Some("5"));
        assert_eq!(file.text((0, 3)).as_deref(), Some("true"));
        assert!(file.invariant_failures.is_empty());
        let guard = file.at((0, 5)).ok_or("missing guard")?.required();
        assert!(
            matches!(&guard, Err(RequiredValueError::Dependency(error))
                if error.cause == "source properties unavailable: scanner failed"
                    && error.path == ["demo.item.rate"]),
            "{guard:?}"
        );
        for row in [4, 6, 7] {
            let result = file.at((0, row)).ok_or("missing property")?.required();
            assert!(
                matches!(&result, Err(RequiredValueError::Invalid(reason)) if reason.contains("scanner failed")),
                "{:?}: {result:?}",
                file.key((0, row))
            );
        }
        Ok(())
    }

    #[test]
    fn invalid_bindings_fail_only_their_own_typed_reads() -> Result<(), Box<dyn std::error::Error>>
    {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      score: {type: integer, allowed-values: [2, 4], formula: "this.value"}
      note: string
"#,
        )?
        .tag_definitions;
        for (local, text) in [
            (Some(Some(FieldValue::Flag(false))), None),
            (Some(Some(FieldValue::Integer(3))), None),
            (None, Some("3")),
        ] {
            let mut outline = Outline::build("test", "notes", b"", &[]);
            outline.nodes[0].type_tag = "system.node".into();
            let mut file = ResolvedFile::new(
                outline,
                defs.clone(),
                BTreeMap::from([(0, vec!["review".into()])]),
            );
            file.bind((0, 0), "review.score".into(), local.clone(), text);
            file.bind((0, 1), "review.note".into(), None, Some("valid"));
            Rules::default().resolve(&mut file, &mut ReceiverInputs::default())?;
            let score = file.at((0, 0)).ok_or("missing score")?;
            assert_eq!(score.contribution(), local);
            assert!(matches!(
                score.required(),
                Err(RequiredValueError::Invalid(_))
            ));
            assert_eq!(file.text((0, 1)).as_deref(), Some("valid"));
        }
        Ok(())
    }

    #[test]
    fn repeated_entries_have_identity_but_no_unique_typed_value() {
        let mut file = ResolvedFile::new(
            Outline::build("test", "notes", b"", &[]),
            TagDefinitions::default(),
            BTreeMap::new(),
        );
        for (index, id) in ["one", "two"].into_iter().enumerate() {
            file.view_declarations
                .insert(id.into(), "review.value".into());
            file.bind((0, index), id.into(), None, Some(id));
        }
        assert!(file.property(0, "review.value").is_err());
        assert_eq!(
            file.origin((0, 1)).expect("stored origin").sources,
            [Source::Calculated(Calculation::Provider)]
        );
        assert_eq!(
            file.property(0, "two")
                .expect("entry")
                .expect("value")
                .required(),
            Ok(&FieldValue::Text("two".into()))
        );
    }
}
