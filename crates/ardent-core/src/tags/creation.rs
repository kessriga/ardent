//! Resolve a format's prospective nodes against the declarations in force at each draft owner.
use std::collections::{BTreeMap, BTreeSet};

use super::{
    DeclarationError, NODE, PropertyDefinition, TagApplication, TagDefinitions, TagReference,
};
use crate::actions::{CreateSignature, DraftNode, DraftProperty};
use crate::view::Fields;

/// Maximum size of one proposed or verified creation subtree.
pub const MAX_DRAFT_NODES: usize = 4096;

impl TagDefinitions {
    /// Evaluate writable calculations only after the draft has its ordinary inputs.
    pub fn split_formula_inputs(
        &self,
        fields: Vec<DraftProperty>,
    ) -> (Vec<DraftProperty>, Vec<DraftProperty>) {
        fields.into_iter().partition(|field| {
            field.stored
                && self
                    .property_definition(&field.declaration)
                    .is_some_and(|def| self.can_calculate_without_input(&def))
        })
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
                    definition
                        .validate_formula(&format!("{owner}.{name}"), self.formula(&definition))?;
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

    /// Bind approval to the requirements and formulas of the actual draft types.
    pub fn creation_requirements<'a>(
        &self,
        types: impl Iterator<Item = &'a str>,
    ) -> Result<String, String> {
        let mut hash = blake3::Hasher::new();
        for ty in types.collect::<BTreeSet<_>>() {
            let sources = self
                .presentation_sources(ty, &[])
                .map_err(|e| e.to_string())?;
            for (key, owners) in self.requirements(ty, &[]).map_err(|e| e.to_string())? {
                let def = self.property_definition(&key);
                let formula = def.as_ref().and_then(|d| self.formula(d));
                let inherited = self.prototype_value(ty, &[], &key);
                let expression = sources.for_field(&key, inherited.as_deref());
                let rule = (ty, key, owners, formula, inherited, expression);
                hash.update(&serde_json::to_vec(&rule).map_err(|e| e.to_string())?);
            }
        }
        Ok(hash.finalize().to_hex().to_string())
    }

    /// Validate the prospective structure and resolve contextual input types, restrictions and requirements.
    /// Source slots retain the component order. Missing, writable project values follow in declaration order.
    pub fn resolve_creation(&self, signature: &mut CreateSignature) -> Result<(), String> {
        if signature.nodes.len() > MAX_DRAFT_NODES {
            return Err("creation exceeds the draft node limit".into());
        }
        let mut draft = signature.clone();
        self.resolve_nodes(&mut draft)?;
        draft.requirements_revision =
            self.creation_requirements(draft.nodes.iter().map(|node| node.node_type.as_str()))?;
        *signature = draft;
        Ok(())
    }

    fn resolve_nodes(&self, draft: &mut CreateSignature) -> Result<(), String> {
        let mut owners = index_owners(self, draft)?;
        let first_stored = draft
            .properties
            .iter()
            .position(|field| field.stored)
            .unwrap_or(draft.properties.len());
        let previous = draft.properties.split_off(first_stored);
        let inputs = index_inputs(draft, &owners)?;
        let mut index = 0;
        while index < draft.nodes.len() {
            let node = &draft.nodes[index];
            let defaults = if node.owner == "." {
                Fields::new()
            } else {
                let parent_node = &draft.nodes[owners[parent(&node.owner)]];
                self.effective_child_defaults(&parent_node.node_type, &[])
                    .map_err(|e| e.to_string())?
                    .into_iter()
                    .find(|(name, _)| draft_owner_component(name) == local(&node.owner))
                    .map(|(_, values)| values)
                    .unwrap_or_default()
            };
            self.resolve_properties(
                node,
                &self
                    .creation_property_keys(&node.node_type)
                    .map_err(|e| e.to_string())?,
                &defaults,
                inputs.get(&node.owner),
                &mut draft.properties,
            )?;
            for child in self
                .required_children(&node.node_type, &[])
                .map_err(|error| error.to_string())?
            {
                let node = &draft.nodes[index];
                let component = draft_owner_component(child);
                let owner = if node.owner == "." {
                    component
                } else {
                    format!("{}/{component}", node.owner)
                };
                if !valid_owner(&owner) {
                    return Err(format!("invalid required child {child:?}"));
                }
                let ty = self
                    .declared_child_type(&node.node_type, child)
                    .unwrap_or(NODE)
                    .to_owned();
                if let Some(existing) = owners.get(&owner) {
                    let actual = &draft.nodes[*existing].node_type;
                    if ty != NODE && actual != &ty && !self.is_format_type(actual, &ty) {
                        return Err(format!(
                            "required child {owner} has type {actual}, expected {ty}"
                        ));
                    }
                } else {
                    if draft.nodes.len() == MAX_DRAFT_NODES {
                        return Err("creation exceeds the draft node limit".into());
                    }
                    owners.insert(owner.clone(), draft.nodes.len());
                    draft.nodes.push(DraftNode {
                        owner,
                        node_type: ty,
                        supplied: vec!["system.root.name".into()],
                    });
                }
            }
            index += 1;
        }
        let generated = &draft.properties[first_stored..];
        if !previous.is_empty()
            && (previous.len() != generated.len()
                || previous.iter().zip(generated).any(|(old, new)| {
                    !old.stored || old.owner != new.owner || old.declaration != new.declaration
                }))
        {
            return Err("invalid stored creation bindings".into());
        }
        Ok(())
    }

    fn resolve_properties(
        &self,
        node: &DraftNode,
        keys: &[String],
        defaults: &Fields,
        inputs: Option<&BTreeMap<String, usize>>,
        fields: &mut Vec<DraftProperty>,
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
            self.resolve_input(&mut fields[*index], node, key, defaults)?;
        }
        for key in keys {
            let Some(definition) = self.property_for(&node.node_type, &[], key) else {
                continue;
            };
            if !definition.required
                || self.derived_property(&node.node_type, &[], key)
                || self.custom_formula(&definition).is_some()
                || supplied.contains(key.as_str())
                || inputs.is_some_and(|m| m.contains_key(key))
            {
                continue;
            }
            if let Some(value) = defaults.get(key)
                && definition
                    .kind()
                    .and_then(|kind| kind.display(value))
                    .filter(|text| !text.is_empty())
                    .and_then(|text| definition.parse(&text))
                    .is_some()
            {
                continue;
            }
            fields.push(self.stored_creation_field(
                &node.node_type,
                &node.owner,
                key,
                definition,
                None,
            )?);
        }
        Ok(())
    }

    /// Resolve required declarations on an actual new node after parsing the caller's source inputs.
    pub fn scanned_creation_fields<'a>(
        &self,
        node_type: &str,
        owner: &str,
        source_value: impl Fn(&str) -> Option<&'a str>,
        child_default: impl Fn(&str) -> Option<&'a str>,
    ) -> Result<Vec<DraftProperty>, String> {
        let keys = self
            .creation_property_keys(node_type)
            .map_err(|e| e.to_string())?;
        let mut fields = Vec::new();
        for key in keys {
            let Some(definition) = self
                .property_for(node_type, &[], &key)
                .filter(|d| d.required)
            else {
                continue;
            };
            if self.derived_property(node_type, &[], &key) {
                continue;
            }
            if self.is_format_member(node_type, &key)
                && source_value(&key)
                    .is_some_and(|v| !v.is_empty() && definition.parse(v).is_some())
            {
                continue;
            }
            fields.push(self.stored_creation_field(
                node_type,
                owner,
                &key,
                definition,
                child_default(&key),
            )?);
        }
        Ok(fields)
    }

    fn stored_creation_field(
        &self,
        node_type: &str,
        owner: &str,
        key: &str,
        definition: PropertyDefinition,
        child_default: Option<&str>,
    ) -> Result<DraftProperty, String> {
        let kind = self
            .writable_child_property(node_type, &[], key)
            .map_err(|e| e.to_string())?
            .map(|(kind, _)| kind)
            .ok_or_else(|| {
                format!("required declaration {key} on {owner} has no value or creation binding")
            })?;
        let default_value = child_default
            .map(str::to_owned)
            .or_else(|| self.prototype_value(node_type, &[], key))
            .filter(|value| {
                self.custom_formula(&definition).is_none()
                    && !value.is_empty()
                    && definition.parse(value).is_some()
            });
        let field = DraftProperty {
            owner: owner.into(),
            suggestion: if default_value.is_none() {
                self.suggestion(key, &definition)
            } else {
                None
            },
            declaration: key.into(),
            description: definition.description,
            value_type: kind,
            allowed_values: definition.choices.into_allowed(),
            constraint: None,
            default_value,
            required: true,
            stored: true,
        };
        validate_required_choices(&field)?;
        Ok(field)
    }

    fn resolve_input(
        &self,
        field: &mut DraftProperty,
        node: &DraftNode,
        key: &str,
        defaults: &Fields,
    ) -> Result<(), String> {
        let definition = self
            .property_for(&node.node_type, &[], key)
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
        let suggestion = self.suggestion(key, &definition);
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
        field.required |= definition.required;
        if let Some(value) = defaults.get(key) {
            field.default_value = Some(
                kind.display(value)
                    .ok_or_else(|| format!("invalid default for {key}"))?,
            );
        }
        if let Some(value) = &field.default_value
            && field.parse_value(value).is_none()
        {
            return Err(format!(
                "default for {key} on {} is outside its declaration",
                node.owner
            ));
        }
        if field.required && field.default_value.is_none() {
            field.suggestion = suggestion.filter(|value| field.parse_value(value).is_some());
        }
        validate_required_choices(field)
    }
}

fn validate_required_choices(field: &DraftProperty) -> Result<(), String> {
    if field.required
        && field.allowed_values.as_ref().is_some_and(|choices| {
            !choices.iter().any(|value| {
                field
                    .value_type
                    .choice_kind()
                    .display(value)
                    .is_some_and(|text| field.value_type.item_type().is_some() || !text.is_empty())
            })
        })
    {
        return Err(format!(
            "no allowed values for {} on {}",
            field.declaration, field.owner
        ));
    }
    Ok(())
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

type DraftInputs = BTreeMap<String, BTreeMap<String, usize>>;

fn index_inputs(
    draft: &CreateSignature,
    owners: &BTreeMap<String, usize>,
) -> Result<DraftInputs, String> {
    let mut inputs = BTreeMap::<String, BTreeMap<String, usize>>::new();
    for (index, field) in draft.properties.iter().enumerate() {
        if !owners.contains_key(&field.owner)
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

/// Encode one child label for use in a slash-separated creation draft owner.
pub fn draft_owner_component(name: &str) -> String {
    if !matches!(name, "." | "..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        return name.into();
    }
    let mut escaped = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_') {
            escaped.push(char::from(byte))
        } else {
            escaped.push_str(&format!("%{byte:02X}"));
        }
    }
    escaped
}

fn parent(owner: &str) -> &str {
    owner.rsplit_once('/').map_or(".", |(parent, _)| parent)
}
fn local(owner: &str) -> &str {
    owner.rsplit('/').next().unwrap_or(owner)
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
