use super::{CALL_FUEL, Instance, MAX_SOURCE_BYTES, RuntimeError, TagNamespace, rich};
use crate::runtime::tags::{self, Registry};
use ardent_core::actions::{CreateSignature, DraftNode, DraftProperty, DraftRole};
use std::collections::{BTreeMap, BTreeSet};

wasmtime::component::bindgen!({ path: "../../wit", world: "source-creation-drafts" });
use super::exports::ardent::format::source_creation::Argument;
pub(super) use exports::ardent::format::creation_drafts::{Binding, Node, Structure};

impl Instance {
    pub(in crate::runtime) fn creation_drafts(
        &mut self,
    ) -> wasmtime::Result<Option<SourceCreationDrafts>> {
        if self
            .component
            .get_export_index(&mut self.store, None, "ardent:format/creation-drafts@0.1.0")
            .is_none()
        {
            return Ok(None);
        }
        let bindings = SourceCreationDrafts::new(&mut self.store, &self.component)?;
        self.prepare()?;
        self.store.set_fuel(CALL_FUEL)?;
        Ok(Some(bindings))
    }
}

/// Earlier packages supplied names only. These bindings are limited to the shipped formats and checked against the package's own declarations.
pub(super) fn legacy(child: &str, args: &[String], registry: &Registry<'_>) -> Option<Structure> {
    let (format, kind) = child.split_once('.')?;
    let names: Vec<_> = args.iter().map(String::as_str).collect();
    let known = match format {
        "rust" => matches!(
            (kind, names.as_slice()),
            (
                "fn" | "struct" | "enum" | "mod" | "trait" | "variant" | "macro",
                ["name"]
            ) | ("union", ["name", "field-name", "declared-type"])
                | (
                    "static" | "const",
                    ["name", "declared-type"] | ["name", "declared-type", "initializer"]
                )
                | ("field", ["declared-type"] | ["name", "declared-type"])
                | ("parameter", ["name", "declared-type"])
                | ("type", ["name"] | ["name", "declared-type"])
                | ("inherent-impl", ["declared-type"])
                | ("trait-impl", ["trait", "declared-type"])
                | ("receiver", ["receiver-form"])
                | ("where-predicate" | "generic", ["declaration"])
                | ("extern", ["abi"])
                | ("attribute", ["meta"])
                | ("doc-comment", ["text"])
        ),
        "markdown" => matches!(
            (kind, names.as_slice()),
            ("heading", ["name"])
                | (
                    "item" | "checkbox" | "paragraph" | "front_matter" | "quote" | "list",
                    ["text"]
                )
                | ("table", ["header"])
                | ("code", ["code"])
        ),
        _ => false,
    };
    if !known {
        return None;
    }
    let mut nodes = vec![Node {
        owner: ".".into(),
        node_type: child.into(),
        supplied: Vec::new(),
    }];
    let mut properties = Vec::new();
    for arg in args {
        let (owner, key) = match (child, arg.as_str()) {
            (_, "name") => (".", "system.root.name".into()),
            ("rust.union", "field-name") => ("first-field", "system.root.name".into()),
            ("rust.union", "declared-type") => ("first-field", "rust.field.declared-type".into()),
            ("rust.inherent-impl" | "rust.trait-impl", "declared-type") => {
                (".", "rust.impl.declared-type".into())
            }
            ("markdown.list", "text") => ("first-item", "markdown.item.text".into()),
            _ => (".", format!("{child}.{arg}")),
        };
        properties.push(Binding {
            input: arg.clone(),
            owner: owner.into(),
            declaration: key,
        });
    }
    if !properties
        .iter()
        .any(|p| p.owner == "." && p.declaration == "system.root.name")
    {
        nodes[0].supplied.push("system.root.name".into());
    }
    let children: &[(&str, &str)] = match child {
        "rust.union" => &[("first-field", "rust.field")],
        "markdown.list" => &[("first-item", "markdown.item")],
        "rust.fn" => &[
            ("generic-params", "rust.generic-params"),
            ("params", "rust.params"),
            ("where", "rust.where"),
            ("body", "rust.body"),
        ],
        _ => &[],
    };
    let mut budget = MAX_SOURCE_BYTES;
    for (owner, ty) in children {
        if registry
            .draft_property(format, ty, "system.root.name", &mut budget)
            .ok()
            .flatten()
            .is_some()
        {
            let supplied = if properties
                .iter()
                .any(|p| p.owner == *owner && p.declaration == "system.root.name")
            {
                vec![]
            } else {
                vec!["system.root.name".into()]
            };
            nodes.push(Node {
                owner: (*owner).into(),
                node_type: (*ty).into(),
                supplied,
            });
        }
    }
    for (child_type, supplied) in [
        ("markdown.heading", "markdown.heading.level"),
        ("markdown.checkbox", "markdown.checkbox.checked"),
    ] {
        if child == child_type {
            nodes[0].supplied.push(supplied.into());
        }
    }
    Some(Structure { nodes, properties })
}

pub(super) fn qualify(
    names: TagNamespace<'_>,
    mut shape: Structure,
) -> Result<Structure, RuntimeError> {
    for node in &mut shape.nodes {
        node.node_type = names.tag(&node.node_type).ok_or(RuntimeError::Invalid(
            "invalid declaration in creation draft",
        ))?;
        for key in &mut node.supplied {
            *key = names.property(key)?;
        }
    }
    for property in &mut shape.properties {
        property.declaration = names.property(&property.declaration)?;
    }
    Ok(shape)
}

pub(super) fn resolve(
    format: &str,
    child: &str,
    shape: Structure,
    args: &[Argument],
    registry: &Registry<'_>,
) -> Result<CreateSignature, RuntimeError> {
    let bad = || RuntimeError::Invalid("invalid creation draft owner or property binding");
    if shape
        .nodes
        .first()
        .is_none_or(|n| n.owner != "." || n.node_type != child)
        || args.len() != shape.properties.len()
    {
        return Err(bad());
    }
    let mut owners = BTreeMap::new();
    let mut bound = BTreeSet::new();
    let mut budget = MAX_SOURCE_BYTES;
    let mut nodes = Vec::new();
    for node in shape.nodes {
        if node.owner != "." {
            let (parent, local) = node.owner.rsplit_once('/').unwrap_or((".", &node.owner));
            if !tags::segment(local) || node.owner.starts_with("./") || !owners.contains_key(parent)
            {
                return Err(bad());
            }
        }
        if owners
            .insert(node.owner.clone(), node.node_type.clone())
            .is_some()
            || registry
                .draft_property(format, &node.node_type, "system.root.name", &mut budget)?
                .is_none()
        {
            return Err(bad());
        }
        for key in &node.supplied {
            if !bound.insert((node.owner.clone(), key.clone()))
                || registry
                    .draft_property(format, &node.node_type, key, &mut budget)?
                    .is_none()
            {
                return Err(bad());
            }
        }
        nodes.push(DraftNode {
            owner: node.owner,
            node_type: node.node_type,
            supplied: node.supplied,
        });
    }
    let mut properties = Vec::new();
    for (arg, binding) in args.iter().zip(shape.properties) {
        let node_type = owners.get(&binding.owner).ok_or_else(bad)?;
        if arg.name != binding.input
            || !bound.insert((binding.owner.clone(), binding.declaration.clone()))
        {
            return Err(bad());
        }
        let value_type = registry
            .draft_property(format, node_type, &binding.declaration, &mut budget)?
            .ok_or_else(bad)?;
        properties.push(DraftProperty {
            owner: binding.owner,
            declaration: binding.declaration,
            role: if arg.required {
                DraftRole::RequiredInput(arg.name.clone())
            } else {
                DraftRole::OptionalInput(arg.name.clone())
            },
            value_type,
            allowed_values: None,
            description: None,
            constraint: None,
            suggestion: None,
            default_value: None,
        });
    }
    Ok(CreateSignature {
        context: Default::default(),
        child_type: child.into(),
        nodes,
        properties,
    })
}

pub(super) fn apply_metadata(
    property: &mut DraftProperty,
    metadata: rich::Metadata,
) -> Result<(), RuntimeError> {
    use ardent_core::tags::ValueType;
    let valid =
        |s: &str| !s.trim().is_empty() && s.len() <= 1024 && !s.chars().any(char::is_control);
    let ty = match metadata.value_type {
        rich::ValueType::Text => ValueType::String,
        rich::ValueType::Integer => ValueType::Integer,
        rich::ValueType::Number => ValueType::Number,
        rich::ValueType::Boolean => ValueType::Boolean,
    };
    if property.value_type != ty
        || !valid(&metadata.description)
        || metadata.constraint.as_deref().is_some_and(|c| !valid(c))
    {
        return Err(RuntimeError::Invalid("invalid creation property metadata"));
    }
    property.description = Some(metadata.description);
    if metadata.constraint.is_some() {
        property.constraint = metadata.constraint;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::tags::exports::ardent::format::node_tags::Declaration;
    fn root(input: &str, owner: &str, declaration: &str) -> Structure {
        Structure {
            nodes: vec![Node {
                owner: ".".into(),
                node_type: "rust.fn".into(),
                supplied: vec![],
            }],
            properties: vec![Binding {
                input: input.into(),
                owner: owner.into(),
                declaration: declaration.into(),
            }],
        }
    }
    #[test]
    fn legacy_requires_an_exact_known_signature_and_resolves_real_declarations()
    -> Result<(), RuntimeError> {
        let declarations = [Declaration {
            name: "fn".into(),
            tags: vec![],
            members: vec![],
        }];
        let registry = Registry::new(&declarations)?;
        let names = vec![String::from("name")];
        let args = [Argument {
            name: "name".into(),
            required: true,
        }];
        let shape = legacy("rust.fn", &names, &registry)
            .ok_or(RuntimeError::Invalid("expected known legacy binding"))?;
        let draft = resolve("rust", "rust.fn", shape, &args, &registry)?;
        assert_eq!(draft.properties[0].owner, ".");
        assert_eq!(draft.properties[0].declaration, "system.root.name");
        assert!(!draft.properties[0].stored());
        assert!(legacy("rust.fn", &[], &registry).is_none());
        assert!(legacy("rust.fn", &["description".into()], &registry).is_none());
        assert!(legacy("other.fn", &names, &registry).is_none());
        let unknown = legacy("rust.field", &["declared-type".into()], &registry)
            .ok_or(RuntimeError::Invalid("expected legacy signature"))?;
        assert!(
            resolve(
                "rust",
                "rust.field",
                unknown,
                &[Argument {
                    name: "declared-type".into(),
                    required: true
                }],
                &registry
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn rejects_mismatched_owner_declaration_slot_and_duplicate_binding() -> Result<(), RuntimeError>
    {
        let declarations = [Declaration {
            name: "fn".into(),
            tags: vec![],
            members: vec![],
        }];
        let registry = Registry::new(&declarations)?;
        let args = [Argument {
            name: "name".into(),
            required: true,
        }];
        for shape in [
            root("wrong", ".", "system.root.name"),
            root("name", "other", "system.root.name"),
            root("name", ".", "rust.fn.unknown"),
        ] {
            assert!(resolve("rust", "rust.fn", shape, &args, &registry).is_err());
        }
        let mut duplicate = root("name", ".", "system.root.name");
        duplicate.nodes[0].supplied.push("system.root.name".into());
        assert!(resolve("rust", "rust.fn", duplicate, &args, &registry).is_err());
        let mut orphan = root("name", ".", "system.root.name");
        orphan.nodes.push(Node {
            owner: "missing/child".into(),
            node_type: "rust.fn".into(),
            supplied: vec![],
        });
        assert!(resolve("rust", "rust.fn", orphan, &args, &registry).is_err());
        Ok(())
    }

    #[test]
    fn rejects_blank_descriptions_control_characters_and_wrong_property_types()
    -> Result<(), RuntimeError> {
        let declarations = [Declaration {
            name: "fn".into(),
            tags: vec![],
            members: vec![],
        }];
        let registry = Registry::new(&declarations)?;
        let mut draft = resolve(
            "rust",
            "rust.fn",
            root("name", ".", "system.root.name"),
            &[Argument {
                name: "name".into(),
                required: true,
            }],
            &registry,
        )?;
        for (description, constraint, ty) in [
            (" ", None, rich::ValueType::Text),
            ("A name", Some("bad\nline"), rich::ValueType::Text),
            ("A name", None, rich::ValueType::Integer),
        ] {
            assert!(
                apply_metadata(
                    &mut draft.properties[0],
                    rich::Metadata {
                        description: description.into(),
                        constraint: constraint.map(String::from),
                        value_type: ty
                    }
                )
                .is_err()
            );
        }
        Ok(())
    }
}
