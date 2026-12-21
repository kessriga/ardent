//! Resolve writable draft inputs separately from strict requirement checks on a finished revision.
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};
use std::io;

use ardent_core::actions::DraftProperty;
use ardent_core::outline::Outline;
use ardent_core::project_tags::TagResults;
use ardent_core::tags::{
    Calculation, RequiredValueError, ResolvedProperty, TagDefinitions, ValueType,
};
use ardent_core::view::{FieldValue, ViewEntry};

use crate::inherited::RequirementValidator;
use crate::{Environment, ResolvedFile, Rules, predicates};

/// Writable declarations that still lack an answer, by receiver path or tag name.
#[derive(Clone, Default)]
pub struct DraftInputs(BTreeMap<String, BTreeMap<String, Answers>>);

#[derive(Clone)]
pub(super) enum Answers {
    Open,
    Fixed(Vec<FieldValue>),
}

impl Answers {
    fn for_field(field: &DraftProperty) -> Self {
        const MAX_CHOICES: usize = 16;
        const BOOLEANS: &[FieldValue] = &[FieldValue::Flag(false), FieldValue::Flag(true)];
        if field.allowed_values.as_deref() == Some(&[]) {
            return Self::Fixed(Vec::new());
        }
        // List choices constrain individual items, not the set of possible lists.
        if field.value_type.item_type().is_some() {
            return Self::Open;
        }
        let Some(choices) = field
            .allowed_values
            .as_deref()
            .or_else(|| (field.value_type == ValueType::Boolean).then_some(BOOLEANS))
        else {
            return Self::Open;
        };
        let eligible: Vec<_> = choices
            .iter()
            .filter_map(|choice| field.parse_value(&field.value_type.display(choice)?))
            .take(MAX_CHOICES + 1)
            .collect();
        if eligible.len() > MAX_CHOICES {
            Self::Open
        } else {
            Self::Fixed(eligible)
        }
    }
}

impl DraftInputs {
    pub fn creation(
        paths: &BTreeMap<String, String>,
        fields: &[DraftProperty],
    ) -> Result<Self, String> {
        let mut draft = Self::default();
        for field in fields {
            let path = paths
                .get(&field.owner)
                .ok_or_else(|| format!("Missing receiver {}", field.owner))?;
            draft.include(path, field);
        }
        Ok(draft)
    }

    pub fn include(&mut self, receiver: &str, field: &DraftProperty) {
        self.0
            .entry(receiver.into())
            .or_default()
            .insert(field.declaration.clone(), Answers::for_field(field));
    }

    pub(super) fn has_receiver(&self, receiver: &str) -> bool {
        self.0.contains_key(receiver)
    }

    pub(super) fn answers(&self, receiver: &str, key: &str) -> Option<&Answers> {
        self.0.get(receiver)?.get(key)
    }
}

/// A formula may satisfy the requirement before the draft needs an authored answer.
pub fn calculated_input(defs: &TagDefinitions, key: &str) -> bool {
    defs.property_definition(key)
        .is_some_and(|def| defs.custom_formula(&def).is_some())
}

pub(super) fn has_required_formulas(defs: &TagDefinitions) -> bool {
    defs.project_requirements()
        .any(|key| calculated_input(defs, key))
}

/// Stored values have their own validation. Only calculated requirements need a file evaluation.
pub fn has_required_calculations(defs: &TagDefinitions) -> bool {
    has_required_formulas(defs)
        || defs
            .computed_expressions()
            .any(|(key, _)| defs.has_requirement(key))
}

/// A declaration shared across several receivers must wait for all of its prerequisites.
#[derive(Default)]
pub struct InputOrder(BTreeMap<String, usize>);

impl InputOrder {
    pub fn validate<'a>(
        &mut self,
        validator: &mut RequirementValidator,
        defs: &TagDefinitions,
        environment: &impl Environment,
        receivers: impl IntoIterator<Item = (&'a str, &'a [String], Option<&'a ViewEntry>)>,
    ) -> Result<(), String> {
        for (base, tags, entry) in receivers {
            for (key, level) in validator.check(defs, environment, base, tags, entry)? {
                let depth = self.0.entry(key).or_default();
                *depth = (*depth).max(level);
            }
        }
        Ok(())
    }

    fn depth(&self, key: &str) -> usize {
        self.0.get(key).copied().unwrap_or_default()
    }

    pub fn ordered<'a, T>(&self, inputs: &'a BTreeMap<String, T>) -> Vec<(&'a String, &'a T)> {
        let mut fields: Vec<_> = inputs.iter().collect();
        fields.sort_by_key(|(key, _)| self.depth(key));
        fields
    }
}

fn needs_input(property: &ResolvedProperty) -> Result<bool, RequiredValueError> {
    if property.input_dependent {
        return Ok(true);
    }
    match property.required() {
        Ok(_) => Ok(false),
        Err(RequiredValueError::MissingInput) => Ok(true),
        Err(RequiredValueError::Missing) if property.calculation != Some(Calculation::Formula) => {
            Ok(true)
        }
        Err(error) => Err(error),
    }
}

/// A prototype can leave an input for its instances or supply a formula that only a node can run.
/// Creation and explicit edits check the individual property strictly.
pub(super) fn tag_failure(property: &ResolvedProperty) -> Option<RequiredValueError> {
    let result = if property.local.is_none() {
        needs_input(property).map(drop)
    } else {
        property.required().map(drop)
    };
    result
        .err()
        .filter(|error| !matches!(error, RequiredValueError::MissingNodeInput(_)))
}

/// Preview and save ask the same questions. An empty set means the proposed tag passed every check.
pub fn check_tag(
    current: &impl Environment,
    defs: &TagDefinitions,
    name: &str,
    outstanding: &mut Vec<DraftProperty>,
) -> io::Result<()> {
    let selecting = |field: &DraftProperty| field.declaration == "system.root.tags";
    if outstanding.iter().any(selecting) {
        // Tag selection can change declarations or supply an inherited answer.
        outstanding.retain(|field| selecting(field) || !calculated_input(defs, &field.declaration));
        if outstanding
            .iter()
            .any(|field| field.check_choices().is_err())
        {
            outstanding.retain(selecting);
        }
    } else {
        let mut programs = Rules::from_environment(current);
        for field in outstanding.iter() {
            programs.draft.include(name, field);
        }
        let catalog = programs.resolve_tags(defs);
        check_tag_values(defs, &catalog, name, outstanding).map_err(io::Error::other)?;
        if outstanding.is_empty() {
            let failures = predicates::check_tags(defs, &catalog, &mut programs)?;
            predicates::validate_tag_change(current, &failures, Some(name))?;
        }
    }
    outstanding
        .iter()
        .try_for_each(DraftProperty::check_choices)
        .map_err(io::Error::other)
}

fn check_tag_values(
    defs: &TagDefinitions,
    results: &TagResults,
    name: &str,
    outstanding: &mut Vec<DraftProperty>,
) -> Result<(), String> {
    for key in defs
        .requirements(name, &[])
        .map_err(|e| e.to_string())?
        .keys()
    {
        let property = defs.resolve_tag_property(results, name, key);
        if let Some(index) = outstanding
            .iter()
            .position(|field| field.declaration == *key)
        {
            if !needs_input(&property).map_err(|error| format!("{key}: {error}"))? {
                outstanding.remove(index);
            }
        } else {
            property
                .required()
                .map_err(|error| format!("{key}: {error}"))?;
        }
    }
    Ok(())
}

/// Identify required calculations for the entire newly scanned subtree, including read-only results.
pub fn required_calculations(
    defs: &TagDefinitions,
    outline: &Outline,
    paths: &BTreeMap<String, String>,
) -> Result<Vec<(String, String)>, String> {
    let mut checks = Vec::new();
    for path in paths.values() {
        let node = outline
            .nodes
            .iter()
            .find(|node| node.path == *path)
            .ok_or_else(|| format!("Missing receiver {path}"))?;
        for key in defs
            .requirements(&node.type_tag, &[])
            .map_err(|e| e.to_string())?
            .into_keys()
        {
            if defs.derived_property(&node.type_tag, &[], &key) || calculated_input(defs, &key) {
                checks.push((path.clone(), key));
            }
        }
    }
    Ok(checks)
}

impl ResolvedFile {
    fn required_property(
        &self,
        node: usize,
        key: &str,
    ) -> Result<&ResolvedProperty, RequiredValueError> {
        self.property(node, key)?.ok_or_else(|| {
            RequiredValueError::Invalid(
                "required calculation or provider has no valid result".into(),
            )
        })
    }

    pub fn check_required(&self, node: usize, key: &str) -> Result<(), RequiredValueError> {
        self.required_property(node, key)?.required().map(drop)
    }

    pub fn receiver_index(&self, path: &str) -> Result<usize, String> {
        self.outline
            .nodes
            .iter()
            .position(|node| node.path == path)
            .ok_or_else(|| format!("Missing receiver {path}"))
    }

    /// Check a field that the caller can still write. An invalid result cannot request a value.
    pub fn needs_input(&self, path: &str, key: &str) -> Result<bool, String> {
        let index = self.receiver_index(path)?;
        self.required_property(index, key)
            .and_then(needs_input)
            .map_err(|error| format!("{path}: {key}: {error}"))
    }

    /// Check every independent branch before asking for the first level of missing inputs.
    pub fn creation_inputs(
        &self,
        environment: &impl Environment,
        paths: &BTreeMap<String, String>,
        pending: Vec<DraftProperty>,
        checks: &[(String, String)],
    ) -> Result<Vec<DraftProperty>, String> {
        let mut questions = BTreeMap::new();
        for (index, field) in pending.iter().enumerate() {
            let path = paths
                .get(&field.owner)
                .ok_or_else(|| format!("Missing receiver {}", field.owner))?;
            questions
                .entry(path.as_str())
                .or_insert_with(BTreeMap::new)
                .insert(field.declaration.as_str(), index);
        }
        let mut levels = vec![Some(0); pending.len()];
        let mut validator = RequirementValidator::new(environment);
        let mut orders = BTreeMap::new();
        for group in checks.chunk_by(|a, b| a.0 == b.0) {
            let path = group[0].0.as_str();
            let index = self.receiver_index(path)?;
            let Some(fields) = questions.get(path) else {
                for (_, key) in group {
                    self.check_required(index, key)
                        .map_err(|error| format!("{path}: {key}: {error}"))?;
                }
                continue;
            };
            let base = self.outline.nodes[index].type_tag.as_str();
            let tags = self.tags.get(&index).map_or(&[][..], Vec::as_slice);
            let depths = match orders.entry((base, tags)) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => entry.insert(validator.check(
                    &self.tag_definitions,
                    environment,
                    base,
                    tags,
                    None,
                )?),
            };
            self.check_creation_branch(index, group, depths, fields, &mut levels)?;
        }
        let first = levels.iter().flatten().min().copied();
        Ok(pending
            .into_iter()
            .zip(levels)
            .filter_map(|(field, level)| (level.is_some() && level == first).then_some(field))
            .collect())
    }

    fn check_creation_branch(
        &self,
        index: usize,
        checks: &[(String, String)],
        depths: &BTreeMap<String, usize>,
        fields: &BTreeMap<&str, usize>,
        levels: &mut [Option<usize>],
    ) -> Result<(), String> {
        let mut ordered: Vec<_> = checks.iter().collect();
        ordered.sort_by_key(|(_, key)| depths.get(key).copied());
        let mut waiting: BTreeSet<_> = fields.keys().copied().collect();
        for (path, key) in ordered {
            let &depth = depths
                .get(key)
                .ok_or_else(|| format!("{path}: no requirement for {key}"))?;
            let question = fields.get(key.as_str()).copied();
            let diagnostic = |error| format!("{path}: {key}: {error}");
            let reads = self
                .property_slot(index, key)
                .map_err(diagnostic)?
                .and_then(|slot| self.draft_reads.get(&slot));
            if reads.is_some_and(|reads| reads.iter().any(|input| waiting.contains(input.as_str())))
            {
                waiting.insert(key);
                if let Some(i) = question {
                    levels[i] = None;
                }
                continue;
            }
            if let Some(i) = question {
                let missing = self
                    .required_property(index, key)
                    .and_then(needs_input)
                    .map_err(diagnostic)?;
                levels[i] = missing.then_some(depth);
                if !missing {
                    waiting.remove(key.as_str());
                }
            } else {
                self.check_required(index, key).map_err(diagnostic)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Rules, predicates::ReceiverInputs};
    use ardent_core::config::Config;
    use ardent_core::view::FieldValue;

    fn input(defs: &TagDefinitions, key: &str) -> Result<DraftProperty, String> {
        DraftProperty::required_stored(
            key,
            defs.property_definition(key).ok_or("missing declaration")?,
        )
    }

    #[test]
    fn a_prototype_may_defer_an_input_but_an_unconditionally_empty_result_fails()
    -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      direct: {type: string, formula: 'this.value'}
      deferred: {type: string, formula: 'this.value == null ? "" : this.value'}
      impossible: {type: string, formula: 'this.value == null ? "" : ""'}
      empty: {type: string, formula: '""'}
      title: {type: string, formula: 'node.name'}
    requires: [review.direct, review.deferred, review.impossible, review.empty, review.title]
"#,
        )?
        .tag_definitions;
        let failures = predicates::tag_failures(&defs, &defs)?;
        assert_eq!(
            failures
                .keys()
                .map(|(_, key)| key.as_str())
                .collect::<Vec<_>>(),
            ["review.empty", "review.impossible"]
        );
        Ok(())
    }

    #[test]
    fn required_calculations_include_inline_and_computed_formulas()
    -> Result<(), Box<dyn std::error::Error>> {
        let schema = "schema: 1\ntag-definitions:\n  review:\n    properties: {score: integer}\n    requires: [review.score]\n";
        for (text, expected) in [
            (schema.to_owned(), false),
            (
                schema.replace("integer", "{type: integer, formula: '1'}"),
                true,
            ),
            (
                format!("{schema}    computed: {{review.score: {{formula: '1'}}}}\n"),
                true,
            ),
        ] {
            let defs = Config::from_yaml(&text)?.tag_definitions;
            assert_eq!(has_required_calculations(&defs), expected, "{text}");
        }
        Ok(())
    }

    #[test]
    fn repeated_draft_fields_leave_budget_for_independent_checks()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut yaml = String::from("schema: 1\ntag-definitions:\n  review:\n    properties:\n");
        let mut fields = Vec::new();
        for i in 0..100 {
            let name = format!("score{i}");
            yaml.push_str(&format!(
                "      {name}: {{type: integer, formula: 'this.value'}}\n"
            ));
            fields.push(format!("review.{name}"));
        }
        yaml.push_str(
            "      blocked: {type: integer, formula: 'node.name == \"New\" ? null : this.value'}\n",
        );
        fields.push("review.blocked".into());
        let defs = Config::from_yaml(&yaml)?.tag_definitions;
        let mut outline = Outline::build("test", "New", b"", &[]);
        outline.nodes[0].type_tag = "review".into();
        let path = outline.nodes[0].path.clone();
        let mut file = ResolvedFile::new(outline, defs, BTreeMap::new());
        let mut rules = Rules::default();
        for (row, key) in fields.into_iter().enumerate() {
            rules
                .draft
                .include(&path, &input(&file.tag_definitions, &key)?);
            file.bind((0, row), key, None, None);
        }
        rules.resolve(&mut file, &mut ReceiverInputs::default(), None)?;
        assert!(file.needs_input(&path, "review.score99")?);
        assert!(
            file.needs_input(&path, "review.blocked")
                .expect_err("no valid answer")
                .contains("required value is missing")
        );
        Ok(())
    }

    #[test]
    fn draft_answers_must_produce_a_valid_required_result() -> Result<(), Box<dyn std::error::Error>>
    {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      wrong: {type: integer, formula: 'this.value == null ? null : "3"'}
      outside: {type: integer, allowed-values: [1, 2], formula: 'this.value == null ? null : 3'}
      blocked: {type: boolean, formula: 'this.value == true ? (node.name == "New" ? null : this.value) : null'}
      impossible: {type: integer, allowed-values: [1, 2], formula: 'this.value == 3 ? this.value : null'}
      operand: {type: integer, allowed-values: [1, 2], formula: 'this.value + 3'}
      possible: {type: integer, allowed-values: [1, 2], formula: 'this.value == 2 ? this.value : null'}
      accepted: {type: boolean, formula: 'replace(this) == true ? false : null'}
      valid: {type: integer, allowed-values: [1, 2], formula: 'this.value == null ? null : 1'}
      blank: {type: dyn, formula: 'this.value == null ? null : ""'}
      dynamic: {type: value, formula: 'this.value == null ? "" : this.value'}
      choice: {type: string, allowed-values: [green, red], formula: 'this.value == "red" ? this.value : ""'}
      empty: {type: string, allowed-values: ["", green], formula: 'this.value == "" ? "green" : null'}
"#,
        )?.tag_definitions;
        let mut outline = Outline::build("test", "New", b"", &[]);
        outline.nodes[0].type_tag = "review".into();
        let mut file = ResolvedFile::new(outline, defs, BTreeMap::new());
        let mut rules = Rules::default();
        let cases = [
            ("wrong", false),
            ("outside", false),
            ("blocked", false),
            ("impossible", false),
            ("operand", false),
            ("possible", true),
            ("accepted", true),
            ("valid", true),
            ("blank", false),
            ("dynamic", true),
            ("choice", true),
            ("empty", false),
        ];
        for (row, (name, _)) in cases.iter().enumerate() {
            let key = format!("review.{name}");
            rules
                .draft
                .include("New", &input(&file.tag_definitions, &key)?);
            file.bind((0, row), key, None, None);
        }
        rules.resolve(&mut file, &mut ReceiverInputs::default(), None)?;
        for (name, possible) in cases {
            let key = format!("review.{name}");
            let question = file.needs_input("New", &key);
            if possible {
                assert!(question?, "{name}");
            } else {
                assert!(
                    question
                        .expect_err("no valid answer")
                        .contains("required value is missing"),
                    "{name}"
                );
            }
            assert!(file.check_required(0, &key).is_err(), "{name}");
        }
        Ok(())
    }

    #[test]
    fn bounded_probes_count_eligible_scalar_answers() -> Result<(), Box<dyn std::error::Error>> {
        for count in [15, 16, 17] {
            let choices = (1..=count).collect::<Vec<_>>();
            let defs = Config::from_yaml(&format!(r#"schema: 1
tag-definitions:
  review:
    properties:
      impossible: {{type: integer, allowed-values: {choices:?}, formula: 'this.value == 20 ? this.value : null'}}
      last: {{type: integer, allowed-values: {choices:?}, formula: 'this.value == {count} ? this.value : null'}}
"#))?.tag_definitions;
            let mut outline = Outline::build("test", "New", b"", &[]);
            outline.nodes[0].type_tag = "review".into();
            let mut file = ResolvedFile::new(outline, defs, BTreeMap::new());
            let mut rules = Rules::default();
            for (row, key) in ["review.impossible", "review.last"].into_iter().enumerate() {
                rules
                    .draft
                    .include("New", &input(&file.tag_definitions, key)?);
                file.bind((0, row), key.into(), None, None);
            }
            rules.resolve(&mut file, &mut ReceiverInputs::default(), None)?;
            assert!(file.needs_input("New", "review.last")?, "{count}");
            let question = file.needs_input("New", "review.impossible");
            if count == 17 {
                assert!(question?);
            } else {
                assert!(
                    question
                        .expect_err("all choices fail")
                        .contains("required value is missing"),
                    "{count}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn creation_waits_for_the_first_missing_dependency() -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      total: {type: integer, formula: 'node.properties.score + this.value'}
      score: {type: integer, formula: 'this.value == null ? null : this.value'}
    requires: [review.total, review.score]
"#,
        )?
        .tag_definitions;
        let mut outline = Outline::build("test", "notes", b"", &[]);
        outline.nodes[0].type_tag = "review".into();
        let paths = BTreeMap::from([(".".to_owned(), outline.nodes[0].path.clone())]);
        let checks = required_calculations(&defs, &outline, &paths)?;
        let mut pending = defs.scanned_creation_fields(
            "review",
            ".",
            |key| (key == "system.root.name").then_some("notes"),
            |_| None,
        )?;
        assert_eq!(pending.len(), 2);
        let mut rules = Rules::default();
        for (answers, expected) in [
            (0, Some("review.score")),
            (1, Some("review.total")),
            (2, None),
        ] {
            let mut file = ResolvedFile::new(outline.clone(), defs.clone(), BTreeMap::new());
            file.bind((0, 2), "system.root.name".into(), None, Some("notes"));
            for (row, key) in ["review.score", "review.total"].into_iter().enumerate() {
                let value = (row < answers).then_some(Some(FieldValue::Integer(3)));
                file.bind((0, row), key.into(), value, None);
            }
            rules.draft = DraftInputs::creation(&paths, &pending)?;
            rules.resolve(&mut file, &mut ReceiverInputs::default(), None)?;
            let questions = file.creation_inputs(&defs, &paths, pending.clone(), &checks)?;
            assert_eq!(questions.len(), usize::from(expected.is_some()));
            assert_eq!(questions.first().map(|f| f.declaration.as_str()), expected);
            if let Some(key) = expected {
                assert!(file.check_required(0, key).is_err());
                pending.retain(|field| field.declaration != key);
            } else {
                assert_eq!(file.text((0, 1)).as_deref(), Some("6"));
            }
        }
        Ok(())
    }
}
