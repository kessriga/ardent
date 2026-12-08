use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

use super::{CALL_FUEL, MAX_SOURCE_BYTES, Registry, Runtime, RuntimeError, Tags, spend};
use crate::runtime::scanner::Node;

wasmtime::component::bindgen!({ path: "../../wit", world: "source-tag-layouts" });
use exports::ardent::format::tag_layouts::Layout;

mod child_types {
    wasmtime::component::bindgen!({ path: "../../wit", world: "source-tag-child-types" });
    pub(super) use exports::ardent::format::tag_child_types::ChildType;
}

use child_types::{ChildType, SourceTagChildTypes};

#[derive(Default)]
pub(in crate::runtime) struct Layouts {
    declarations: Vec<Layout>,
    child_types: Vec<ChildType>,
}

pub(super) struct CheckedLayout {
    pub(super) declaration: Layout,
    pub(super) child_types: BTreeMap<String, String>,
}

impl Runtime {
    pub(in crate::runtime) fn tag_layouts(&mut self) -> Result<Layouts, RuntimeError> {
        self.call(|i| {
            let mut layouts = Layouts::default();
            if i.component
                .get_export_index(&mut i.store, None, "ardent:format/tag-layouts@0.1.0")
                .is_some()
            {
                let bindings = SourceTagLayouts::new(&mut i.store, &i.component)?;
                i.store.set_fuel(CALL_FUEL)?;
                layouts.declarations = bindings
                    .ardent_format_tag_layouts()
                    .call_layouts(&mut i.store)?;
            }
            if i.component
                .get_export_index(&mut i.store, None, "ardent:format/tag-child-types@0.1.0")
                .is_some()
            {
                let bindings = SourceTagChildTypes::new(&mut i.store, &i.component)?;
                i.store.set_fuel(CALL_FUEL)?;
                layouts.child_types = bindings
                    .ardent_format_tag_child_types()
                    .call_child_types(&mut i.store)?;
            }
            Ok(layouts)
        })
    }
}

impl Layouts {
    pub(in crate::runtime) fn is_empty(&self) -> bool {
        self.declarations.is_empty() && self.child_types.is_empty()
    }
}

pub(super) fn checked(
    layouts: Layouts,
    registry: &Registry<'_>,
) -> Result<BTreeMap<String, CheckedLayout>, RuntimeError> {
    let mut result = BTreeMap::new();
    let mut budget = MAX_SOURCE_BYTES;
    let mut typed = BTreeMap::<String, BTreeMap<String, String>>::new();
    for child in layouts.child_types {
        spend(
            &mut budget,
            size_of::<ChildType>() + child.parent.len() + child.child.len() + child.tag.len(),
        )?;
        if !registry.members.contains_key(child.tag.as_str()) {
            return Err(RuntimeError::Invalid("unknown declared child type"));
        }
        if registry.mixins.contains(child.tag.as_str()) {
            return Err(RuntimeError::Invalid(
                "declared child type must be structural",
            ));
        }
        if typed
            .entry(child.parent)
            .or_default()
            .insert(child.child, child.tag)
            .is_some()
        {
            return Err(RuntimeError::Invalid("duplicate declared child type"));
        }
    }
    for layout in layouts.declarations {
        spend(&mut budget, layout.tag.len() + size_of::<Layout>())?;
        if !registry.members.contains_key(layout.tag.as_str()) {
            return Err(RuntimeError::Invalid("layout for an unknown format tag"));
        }
        if let Some(spelling) = &layout.empty_spelling {
            spend(&mut budget, spelling.len())?;
            if spelling.is_empty() || spelling.chars().any(char::is_whitespace) {
                return Err(RuntimeError::Invalid(
                    "empty spelling must contain only non-whitespace characters",
                ));
            }
        }
        let mut names = BTreeSet::new();
        for name in &layout.children {
            spend(&mut budget, name.len() + size_of::<String>())?;
            if name.trim().is_empty() || !names.insert(name) {
                return Err(RuntimeError::Invalid(
                    "empty or duplicate declared child name",
                ));
            }
        }
        let child_types = typed.remove(&layout.tag).unwrap_or_default();
        if child_types.keys().any(|name| !names.contains(name)) {
            return Err(RuntimeError::Invalid("type for an undeclared layout child"));
        }
        let name = layout.tag.clone();
        let checked = CheckedLayout {
            declaration: layout,
            child_types,
        };
        if result.insert(name, checked).is_some() {
            return Err(RuntimeError::Invalid("duplicate format tag layout"));
        }
    }
    if !typed.is_empty() {
        return Err(RuntimeError::Invalid("child type for an unknown layout"));
    }
    Ok(result)
}

impl Tags {
    pub(in crate::runtime) fn declared_names(
        &self,
        layouts: Layouts,
        nodes: &[Node],
    ) -> Result<BTreeSet<usize>, RuntimeError> {
        let registry = Registry::new(&self.declarations)?;
        if !registry.mixins.is_empty()
            && nodes.iter().enumerate().any(|(i, node)| {
                registry.mixins.contains(
                    self.types
                        .get(&(i + 1))
                        .map_or(node.kind.as_str(), String::as_str),
                )
            })
        {
            return Err(RuntimeError::Invalid(
                "a source node cannot have a mixin as its type",
            ));
        }
        if layouts.is_empty() {
            return Ok(BTreeSet::new());
        }
        let layouts = checked(layouts, &registry)?;
        let mut required = BTreeMap::new();
        let mut node_types = Vec::with_capacity(nodes.len() + 1);
        let mut budget = MAX_SOURCE_BYTES;
        let kinds = std::iter::once("file").chain(nodes.iter().map(|n| n.kind.as_str()));
        for (index, kind) in kinds.enumerate() {
            let tag = self.types.get(&index).map_or(kind, String::as_str);
            node_types.push(tag);
            if let Entry::Vacant(slot) = required.entry(tag) {
                slot.insert(required_children(tag, &registry, &layouts, &mut budget)?);
            }
        }
        let mut matched: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
        let mut named = BTreeSet::new();
        for (index, node) in nodes.iter().enumerate() {
            let parent = node.parent.map_or(0, |p| p as usize + 1);
            let parent_type = node_types
                .get(parent)
                .ok_or(RuntimeError::Invalid("layout parent outside outline"))?;
            if let Some(expected_type) = required[parent_type].get(node.label.as_str()) {
                if let Some(&expected_type) = expected_type.as_ref()
                    && node_types[index + 1] != expected_type
                    && !registry.includes(node_types[index + 1], expected_type, &mut budget)?
                {
                    return Err(RuntimeError::Invalid(
                        "declared child has an incompatible type in scan",
                    ));
                }
                spend(&mut budget, size_of::<usize>() + size_of::<&str>())?;
                if !matched.entry(parent).or_default().insert(&node.label) {
                    return Err(RuntimeError::Invalid("duplicate required child in scan"));
                }
                named.insert(index + 1);
            }
        }
        for (index, tag) in node_types.into_iter().enumerate() {
            if matched.get(&index).map_or(0, BTreeSet::len) != required[tag].len() {
                return Err(RuntimeError::Invalid("missing required child in scan"));
            }
        }
        Ok(named)
    }
}

fn required_children<'a>(
    tag: &str,
    registry: &Registry<'_>,
    layouts: &'a BTreeMap<String, CheckedLayout>,
    budget: &mut usize,
) -> Result<BTreeMap<&'a str, Option<&'a str>>, RuntimeError> {
    let mut names = BTreeMap::new();
    registry.visit_tags(tag, budget, |owner, budget| {
        if let Some(layout) = layouts.get(owner) {
            for child in &layout.declaration.children {
                spend(budget, size_of::<(&str, Option<&str>)>())?;
                let expected = names.entry(child.as_str()).or_default();
                if let Some(child_type) = layout.child_types.get(child) {
                    *expected = Some(child_type.as_str());
                }
            }
        }
        Ok(())
    })?;
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::scanner::ByteRange;
    use crate::runtime::tags::Declaration;

    fn layout() -> Layout {
        Layout {
            tag: "section".into(),
            children: vec!["body".into()],
            allow_custom_children: false,
            allow_custom_properties: true,
            show_when_empty: None,
            empty_spelling: None,
        }
    }

    fn layouts() -> Layouts {
        Layouts {
            declarations: vec![layout()],
            ..Layouts::default()
        }
    }

    fn node(kind: &str, parent: Option<u32>) -> Node {
        Node {
            parent,
            kind: kind.into(),
            label: kind.into(),
            span: ByteRange { start: 0, end: 0 },
            label_ranges: Vec::new(),
        }
    }

    fn declaration(name: &str, tags: &[&str]) -> Declaration {
        Declaration {
            name: name.into(),
            tags: tags.iter().map(|name| (*name).into()).collect(),
            members: Vec::new(),
        }
    }

    fn typed_child(parent: &str, child: &str, tag: &str) -> ChildType {
        ChildType {
            parent: parent.into(),
            child: child.into(),
            tag: tag.into(),
        }
    }

    #[test]
    fn rejects_invalid_child_type_declarations_before_scanning() -> Result<(), RuntimeError> {
        let declarations = [
            declaration("section", &[]),
            declaration("paragraph", &[]),
            declaration("shared", &["#system.tag"]),
        ];
        let registry = Registry::new(&declarations)?;
        for child_types in [
            vec![typed_child("missing", "body", "paragraph")],
            vec![typed_child("section", "absent", "paragraph")],
            vec![typed_child("section", "body", "missing")],
            vec![typed_child("section", "body", "shared")],
            vec![
                typed_child("section", "body", "paragraph"),
                typed_child("section", "body", "paragraph"),
            ],
        ] {
            assert!(
                checked(
                    Layouts {
                        child_types,
                        ..layouts()
                    },
                    &registry
                )
                .is_err()
            );
        }
        Ok(())
    }

    #[test]
    fn scanned_children_must_have_the_advertised_type_or_a_refinement() -> Result<(), RuntimeError>
    {
        let tags = Tags {
            declarations: vec![
                declaration("section", &[]),
                declaration("review", &["section"]),
                declaration("paragraph", &[]),
                declaration("intro", &["paragraph"]),
            ],
            ..Tags::default()
        };
        let typed = || Layouts {
            child_types: vec![typed_child("section", "body", "paragraph")],
            ..layouts()
        };
        let mut nodes = [node("review", None), node("intro", Some(0))];
        nodes[1].label = "body".into();
        assert_eq!(tags.declared_names(typed(), &nodes)?, BTreeSet::from([2]));
        nodes[1].kind = "paragraph".into();
        assert_eq!(tags.declared_names(typed(), &nodes)?, BTreeSet::from([2]));
        nodes[1].kind = "other".into();
        assert!(matches!(
            tags.declared_names(typed(), &nodes),
            Err(RuntimeError::Invalid(
                "declared child has an incompatible type in scan"
            ))
        ));
        assert_eq!(tags.declared_names(layouts(), &nodes)?, BTreeSet::from([2]));
        Ok(())
    }

    #[test]
    fn checks_direct_children_of_the_refined_type_and_its_tags() -> Result<(), RuntimeError> {
        let tags = Tags {
            declarations: vec![
                declaration("section", &[]),
                declaration("review", &["section"]),
            ],
            types: BTreeMap::from([(1, "review".into())]),
            ..Tags::default()
        };
        let mut nodes = vec![node("item", None), node("body", Some(0))];
        assert_eq!(tags.declared_names(layouts(), &nodes)?, BTreeSet::from([2]));
        nodes[1].parent = None;
        assert!(tags.declared_names(layouts(), &nodes).is_err());
        nodes[1].parent = Some(0);
        nodes.push(node("body", Some(0)));
        assert!(tags.declared_names(layouts(), &nodes).is_err());
        Ok(())
    }
}
