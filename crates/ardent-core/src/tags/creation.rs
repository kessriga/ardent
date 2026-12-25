//! Bind the format inputs first. Only the scanned outline can supply stored property owners.
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};
use std::hash::{DefaultHasher, Hash, Hasher};

use super::{
    AssignmentError, DeclarationError, Defaults, TagApplication, TagDefinitions, TagReference,
};
use crate::actions::{CreateSignature, CreationInputs, DraftNode, DraftProperty};
use crate::outline::{self, Node, Outline};
use crate::view::{Anchor, FieldValue, Fields, Reference, ViewEntry};
use indexmap::IndexMap;
use serde::Serialize;

/// A catalog or parent membership change invalidates partial construction answers.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct CreationContext {
    catalog: u64,
    parent_tags: Vec<String>,
}

/// Use the same parent membership for grants and inherited defaults.
pub struct CreationParent<'a> {
    definitions: &'a TagDefinitions,
    grants: BTreeSet<&'a str>,
    context: CreationContext,
}

impl CreationParent<'_> {
    pub fn permits(&self, child_type: &str) -> bool {
        self.grants.contains(child_type)
    }

    pub fn offer(&self, signature: &CreateSignature) -> Result<Option<CreateSignature>, String> {
        self.permits(&signature.child_type)
            .then(|| self.definitions.resolve_creation(&self.context, signature))
            .transpose()
    }
}

impl CreationInputs<'_> {
    /// The scanned outline supplies every target, including descendants introduced by source text.
    pub fn bind(
        self,
        definitions: &TagDefinitions,
        outline: &Outline,
        result: &str,
        validate: impl FnMut(&DraftProperty, &FieldValue) -> Result<(), String>,
        resolve: impl FnMut(&str) -> Result<Option<Reference>, String>,
    ) -> Result<StoredInputs, String> {
        let parent = outline::parent_path(result).ok_or("created node has no parent")?;
        let parent = outline
            .nodes
            .iter()
            .position(|node| node.path == parent)
            .ok_or("missing creation parent")?;
        let tags = BTreeMap::from([(parent, self.signature().context.parent_tags.clone())]);
        let defaults = Defaults::resolve(definitions, outline, &tags).map_err(|e| e.to_string())?;
        let subtree = CreationSubtree::scan(outline, result, &defaults, self.signature())?;
        subtree.bind(self, validate, resolve)
    }
}

/// Maximum size of one format description or proposed creation subtree.
pub const MAX_DRAFT_NODES: usize = 4096;

struct CreationDeclarations {
    stored: BTreeMap<String, DraftProperty>,
    revision: String,
}

struct CreationSubtree<'a> {
    nodes: BTreeMap<&'a str, &'a Node>,
    declarations: BTreeMap<&'a str, CreationDeclarations>,
    revision: CreationRevision,
}

impl<'a> CreationSubtree<'a> {
    fn scan(
        outline: &'a Outline,
        result: &str,
        defaults: &Defaults<'_>,
        signature: &CreateSignature,
    ) -> Result<Self, String> {
        let prefix = format!("{result}/");
        let mut nodes = BTreeMap::new();
        let mut declarations = BTreeMap::new();
        let mut hash = blake3::Hasher::new();
        hash.update(&serde_json::to_vec(signature).map_err(|e| e.to_string())?);
        for (index, node) in outline.nodes.iter().enumerate() {
            let path = if node.path == result {
                "."
            } else if let Some(relative) = node.path.strip_prefix(&prefix) {
                relative
            } else {
                continue;
            };
            if nodes.len() >= MAX_DRAFT_NODES {
                return Err("creation exceeds the draft node limit".into());
            }
            if nodes.insert(path, node).is_some() {
                return Err(format!("ambiguous creation path {path}"));
            }
            let ty = node.type_tag.as_str();
            let schema = match declarations.entry(ty) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => entry.insert(defaults.schema.creation_declarations(ty)?),
            };
            let facts = (
                &node.path,
                ty,
                &schema.revision,
                defaults.contributions(index),
            );
            hash.update(&serde_json::to_vec(&facts).map_err(|e| e.to_string())?);
        }
        if !nodes.contains_key(".") {
            return Err("missing proposed node".into());
        }
        Ok(Self {
            nodes,
            declarations,
            revision: CreationRevision(hash.finalize().to_hex().to_string()),
        })
    }
}

impl CreationDeclarations {
    fn writable(&self, name: &str) -> Result<&DraftProperty, String> {
        if let Some(field) = self.stored.get(name) {
            return Ok(field);
        }
        let mut matches = self.stored.values().filter(|field| {
            field
                .declaration
                .rsplit_once('.')
                .is_some_and(|(_, local)| local == name)
        });
        let Some(field) = matches.next() else {
            return Err(format!("unknown or read-only property {name}"));
        };
        if let Some(other) = matches.next() {
            return Err(format!(
                "ambiguous property {name}, use {} or {}",
                field.declaration, other.declaration
            ));
        }
        Ok(field)
    }
}

/// All entries have been checked against the proposed nodes and their declarations.
pub struct StoredInputs {
    revision: CreationRevision,
    entries: Vec<ViewEntry>,
}

impl StoredInputs {
    pub fn into_parts(self) -> (CreationRevision, Vec<ViewEntry>) {
        (self.revision, self.entries)
    }
}

impl CreationSubtree<'_> {
    fn bind(
        self,
        inputs: CreationInputs<'_>,
        mut validate: impl FnMut(&DraftProperty, &FieldValue) -> Result<(), String>,
        mut resolve: impl FnMut(&str) -> Result<Option<Reference>, String>,
    ) -> Result<StoredInputs, String> {
        let mut rows = BTreeMap::new();
        for binding in inputs.pending {
            let node = *self
                .nodes
                .get(binding.owner.as_str())
                .ok_or_else(|| format!("unknown created node {}", binding.owner))?;
            let schema = self
                .declarations
                .get(node.type_tag.as_str())
                .ok_or("missing node declarations")?;
            let field = schema
                .writable(&binding.declaration)
                .map_err(|error| format!("{error} on {}", node.path))?;
            let (_, fields) = rows
                .entry(node.path.as_str())
                .or_insert_with(|| (node, BTreeMap::new()));
            if fields
                .insert(&field.declaration, (field, binding.value.as_str()))
                .is_some()
            {
                return Err(format!(
                    "duplicate value for {} on {}",
                    field.declaration, node.path
                ));
            }
        }
        let mut entries = Vec::with_capacity(rows.len());
        for (node, bindings) in rows.into_values() {
            let mut fields = Fields::with_capacity(bindings.len());
            let mut refs = IndexMap::new();
            for (key, (field, raw)) in bindings {
                let context = |why: String| format!("{key} on {}: {why}", node.path);
                let value = field
                    .parse_stored(raw, |path| {
                        Ok(resolve(path)?
                            .map(|link| refs.entry(link.path.clone()).or_insert(link).path.clone()))
                    })
                    .map_err(context)?;
                validate(field, &value).map_err(context)?;
                fields.insert(key.clone(), value);
            }
            entries.push(ViewEntry {
                id: None,
                created: None,
                anchor: Anchor::for_node(node),
                fields,
                properties: Default::default(),
                owned_empty: Default::default(),
                requires: Vec::new(),
                disabled_action_candidates: Default::default(),
                refs: refs.into_values().collect(),
            });
        }
        Ok(StoredInputs {
            revision: self.revision,
            entries,
        })
    }
}

#[derive(Clone, Debug)]
pub struct CreationRevision(String);

impl CreationRevision {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TagDefinitions {
    /// Resolve creation inputs on the prospective owner, including its own prototype edges.
    pub(crate) fn with_draft_tag(&self, name: &str, base: &str, tags: Vec<String>) -> Self {
        let mut proposed = self.clone();
        proposed.custom.insert(
            name.into(),
            super::CustomTag {
                type_tag: base.into(),
                tags: tags.into_iter().map(TagReference::from).collect(),
                ..Default::default()
            },
        );
        proposed
    }

    /// Property slots supplied by the chosen type and the prototypes required on each instance.
    pub(crate) fn creation_property_keys(
        &self,
        type_tag: &str,
    ) -> Result<Vec<String>, super::AssignmentError> {
        self.properties_through(type_tag, &[], super::PrototypeEdges::Required)
    }

    pub(super) fn declared_tag_refs(&self, owner: &str) -> impl Iterator<Item = &TagReference> {
        self.declaration(owner)
            .into_iter()
            .flat_map(|(tags, _)| tags)
            .chain(
                self.extensions
                    .get(owner)
                    .into_iter()
                    .flat_map(|ext| &ext.tags),
            )
    }

    /// Structured references specify required or optional application at this declaration site.
    pub fn tag_applications(&self, owner: &str) -> Vec<&TagApplication> {
        self.declared_tag_refs(owner)
            .filter_map(|reference| match reference {
                TagReference::Application(application) => Some(application),
                TagReference::Prototype(_) => None,
            })
            .collect()
    }

    pub(super) fn validate_creation_declarations(&self) -> Result<(), DeclarationError> {
        for owner in self
            .custom
            .keys()
            .chain(self.extensions.keys())
            .chain(self.formats.keys())
            .collect::<BTreeSet<_>>()
        {
            let mut seen = BTreeSet::new();
            for reference in self.declared_tag_refs(owner) {
                if !seen.insert(reference.id()) {
                    return Err(
                        format!("{owner}: duplicate tag reference {:?}", reference.id()).into(),
                    );
                }
                if let TagReference::Application(edge) = reference
                    && !self.custom.contains_key(&edge.tag)
                    && !self.formats.get(&edge.tag).is_some_and(|tag| {
                        !tag.is_node && tag.view_plugin.is_some() && edge.required
                    })
                {
                    return Err(format!(
                        "{owner}: applied tag {:?} must be a custom tag",
                        edge.tag
                    )
                    .into());
                }
            }
            let declared = self
                .declaration(owner)
                .map(|(_, members)| members)
                .into_iter()
                .chain(self.extensions.get(owner).map(|tag| &tag.properties));
            for members in declared {
                for (name, member) in members.iter() {
                    let definition = member.property_definition();
                    self.validate_saved_formula(&format!("{owner}.{name}"), &definition)?;
                    if definition.formula.local().is_some()
                        && self
                            .expressions_on(owner)
                            .is_some_and(|rules| rules.contains_key(&format!("{owner}.{name}")))
                    {
                        return Err(format!(
                            "{owner}.{name}: conflicting formula and computed settings"
                        )
                        .into());
                    }
                    if definition.default.is_some() {
                        definition.validate_declared_default(&format!("{owner}.{name}"))?;
                    }
                    let kind = member.settings().0.choice_kind();
                    if let Some(choices) = definition.choices.allowed()
                        && let Some(value) =
                            choices.iter().find(|value| kind.display(value).is_none())
                    {
                        return Err(format!(
                            "{owner}.{name}: allowed value {value:?} is outside its {} declaration",
                            kind.type_name()
                        )
                        .into());
                    }
                }
            }
        }
        Ok(())
    }

    fn creation_declarations(&self, ty: &str) -> Result<CreationDeclarations, String> {
        let keys = self.creation_property_keys(ty).map_err(|e| e.to_string())?;
        let sources = self
            .presentation_sources(ty, &[])
            .map_err(|e| e.to_string())?;
        let required = self.requirements(ty, &[]).map_err(|e| e.to_string())?;
        let writable = self
            .writable_instance_members(ty, &[])
            .map_err(|e| e.to_string())?;
        let mut hash = blake3::Hasher::new();
        let mut stored = BTreeMap::new();
        for key in &keys {
            let owners = required.get(key);
            let accepts = writable.contains_key(key);
            if !accepts && owners.is_none() {
                continue;
            }
            let Some(definition) = self.declared_property_definition(key) else {
                continue;
            };
            let inherited = self
                .prototype_contributions(ty, key, &definition)
                .map_err(|error| error.to_string())?;
            let text = inherited
                .effective()
                .and_then(|value| definition.kind()?.display(value));
            let facts = (
                key,
                owners,
                accepts,
                definition.value_type.declared(),
                self.formula(&definition),
                &inherited,
                sources.for_field(key, text.as_deref()),
                &definition.default,
                definition.choices.declared(),
            );
            hash.update(&serde_json::to_vec(&facts).map_err(|e| e.to_string())?);
            if accepts {
                let field =
                    DraftProperty::stored_binding(key, self.resolve_member_choices(definition))?;
                stored.insert(key.clone(), field);
            }
        }
        Ok(CreationDeclarations {
            stored,
            revision: hash.finalize().to_hex().to_string(),
        })
    }

    pub fn creation_parent(
        &self,
        type_tag: &str,
        assigned: &[String],
    ) -> Result<CreationParent<'_>, AssignmentError> {
        let mut hash = DefaultHasher::new();
        self.hash(&mut hash);
        Ok(CreationParent {
            definitions: self,
            grants: self.create_grants(type_tag, assigned)?,
            context: CreationContext {
                catalog: hash.finish(),
                parent_tags: assigned.to_vec(),
            },
        })
    }

    fn resolve_creation(
        &self,
        context: &CreationContext,
        signature: &CreateSignature,
    ) -> Result<CreateSignature, String> {
        if signature.nodes.len() > MAX_DRAFT_NODES {
            return Err("creation exceeds the draft node limit".into());
        }
        let mut draft = signature.clone();
        let owners = index_owners(self, &draft)?;
        let inputs = index_inputs(&draft, &owners)?;
        for node in &draft.nodes {
            let keys = self
                .creation_property_keys(&node.node_type)
                .map_err(|e| e.to_string())?;
            self.resolve_inputs(node, &keys, inputs.get(&node.owner), &mut draft.properties)?;
        }
        draft.context = context.clone();
        Ok(draft)
    }

    fn resolve_inputs(
        &self,
        node: &DraftNode,
        keys: &[String],
        inputs: Option<&BTreeMap<String, usize>>,
        fields: &mut [DraftProperty],
    ) -> Result<(), String> {
        let known: BTreeSet<_> = keys.iter().map(String::as_str).collect();
        let mut supplied = BTreeSet::new();
        for key in &node.supplied {
            if !known.contains(key.as_str())
                || !self.is_format_member(&node.node_type, key)
                || !supplied.insert(key.as_str())
            {
                return Err(format!(
                    "unknown or duplicate supplied declaration {key} on {}",
                    node.owner
                ));
            }
        }
        for (key, index) in inputs.into_iter().flatten() {
            if !known.contains(key.as_str())
                || !self.is_format_member(&node.node_type, key)
                || supplied.contains(key.as_str())
            {
                return Err(format!(
                    "inapplicable or already supplied declaration {key} on {}",
                    node.owner
                ));
            }
            self.resolve_input(&mut fields[*index], node, key)?;
        }
        Ok(())
    }

    fn resolve_input(
        &self,
        field: &mut DraftProperty,
        node: &DraftNode,
        key: &str,
    ) -> Result<(), String> {
        let definition = self
            .property_definition(key)
            .ok_or_else(|| format!("missing declaration {key}"))?;
        let kind = definition
            .kind()
            .ok_or_else(|| format!("unsupported value type for {key}"))?;
        let offered = field.value_type;
        if offered != kind && offered != kind.unconfigured() {
            return Err(format!("value type mismatch for {key} on {}", node.owner));
        }
        field.value_type = kind;
        if field.allowed_values.as_ref().is_some_and(|choices| {
            choices
                .iter()
                .any(|choice| offered.choice_kind().display(choice).is_none())
        }) {
            return Err(format!("invalid contextual allowed value for {key}"));
        }
        if offered != kind
            && let Some(choices) = &mut field.allowed_values
        {
            choices.retain(|choice| kind.choice_kind().display(choice).is_some());
        }
        let suggestion = (field.required() && field.default_value.is_none())
            .then(|| self.suggestion(key, &definition))
            .flatten();
        if let Some(restriction) = definition.choices.into_allowed() {
            if let Some(choices) = &mut field.allowed_values {
                choices.retain(|choice| {
                    kind.choice_kind()
                        .display(choice)
                        .and_then(|text| {
                            kind.choice_kind().parse_allowed(&text, Some(&restriction))
                        })
                        .is_some()
                });
            } else {
                field.allowed_values = Some(restriction)
            }
        }
        field.description = field.description.take().or(definition.description);
        if let Some(value) = &field.default_value
            && field.parse_value(value).is_none()
        {
            return Err(format!(
                "default for {key} on {} is outside its declaration",
                node.owner
            ));
        }
        if field.required() && field.default_value.is_none() {
            field.suggestion = suggestion.filter(|value| field.parse_value(value).is_some());
        }
        field.retain_required_choices();
        field.check_choices()
    }
}

fn index_owners(
    definitions: &TagDefinitions,
    draft: &CreateSignature,
) -> Result<BTreeMap<String, usize>, String> {
    let mut owners = BTreeMap::new();
    for (index, node) in draft.nodes.iter().enumerate() {
        if !valid_owner(&node.owner)
            || !definitions.contains_tag(&node.node_type)
            || owners.insert(node.owner.clone(), index).is_some()
        {
            return Err(format!(
                "invalid draft owner {:?} with type {:?}",
                node.owner, node.node_type
            ));
        }
    }
    let Some(&root) = owners.get(".") else {
        return Err("creation requires a root draft owner".into());
    };
    if draft.nodes[root].node_type != draft.child_type {
        return Err("draft root has the wrong child type".into());
    }
    for owner in owners.keys().filter(|owner| owner.as_str() != ".") {
        if !owners.contains_key(parent(owner)) {
            return Err(format!("missing parent for draft owner {owner}"));
        }
    }
    Ok(owners)
}

type InputPositions = BTreeMap<String, BTreeMap<String, usize>>;

fn index_inputs(
    draft: &CreateSignature,
    owners: &BTreeMap<String, usize>,
) -> Result<InputPositions, String> {
    let mut inputs = BTreeMap::<String, BTreeMap<String, usize>>::new();
    for (index, field) in draft.properties.iter().enumerate() {
        if field.stored()
            || !owners.contains_key(&field.owner)
            || inputs
                .entry(field.owner.clone())
                .or_default()
                .insert(field.declaration.clone(), index)
                .is_some()
        {
            return Err(format!(
                "unknown owner or duplicate draft binding {} on {}",
                field.declaration, field.owner
            ));
        }
    }
    Ok(inputs)
}

fn parent(owner: &str) -> &str {
    owner.rsplit_once('/').map_or(".", |(parent, _)| parent)
}
fn valid_owner(owner: &str) -> bool {
    owner == "."
        || owner.len() <= 4096
            && owner.split('/').count() <= 256
            && owner.split('/').all(|part| {
                !part.trim().is_empty()
                    && part.trim() == part
                    && !matches!(part, "." | "..")
                    && !part.chars().any(char::is_control)
            })
}

#[cfg(test)]
mod tests;
