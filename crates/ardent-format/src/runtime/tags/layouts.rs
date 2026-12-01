use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

use super::{CALL_FUEL, MAX_SOURCE_BYTES, Registry, Runtime, RuntimeError, Tags, spend};
use crate::runtime::scanner::Node;

wasmtime::component::bindgen!({ path: "../../wit", world: "source-tag-layouts" });
use exports::ardent::format::tag_layouts::Layout;

impl Runtime {
    pub(in crate::runtime) fn tag_layouts(&mut self) -> Result<Vec<Layout>, RuntimeError> {
        self.call(|i| {
            if i.component
                .get_export_index(&mut i.store, None, "ardent:format/tag-layouts@0.1.0")
                .is_none()
            {
                return Ok(Vec::new());
            }
            let bindings = SourceTagLayouts::new(&mut i.store, &i.component)?;
            i.store.set_fuel(CALL_FUEL)?;
            bindings
                .ardent_format_tag_layouts()
                .call_layouts(&mut i.store)
        })
    }
}

pub(super) fn checked(
    layouts: Vec<Layout>,
    registry: &Registry<'_>,
) -> Result<BTreeMap<String, Layout>, RuntimeError> {
    let mut result = BTreeMap::new();
    let mut budget = MAX_SOURCE_BYTES;
    for layout in layouts {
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
        if result.insert(layout.tag.clone(), layout).is_some() {
            return Err(RuntimeError::Invalid("duplicate format tag layout"));
        }
    }
    Ok(result)
}

impl Tags {
    pub(in crate::runtime) fn declared_names(
        &self,
        layouts: Vec<Layout>,
        nodes: &[Node],
    ) -> Result<BTreeSet<usize>, RuntimeError> {
        if layouts.is_empty() {
            return Ok(BTreeSet::new());
        }
        let registry = Registry::new(&self.declarations)?;
        let layouts = checked(layouts, &registry)?;
        let mut required = BTreeMap::new();
        let mut node_types = Vec::with_capacity(nodes.len() + 1);
        let mut budget = MAX_SOURCE_BYTES;
        let kinds = std::iter::once("file").chain(nodes.iter().map(|n| n.kind.as_str()));
        for (index, kind) in kinds.enumerate() {
            let tag = self.types.get(&index).map_or(kind, String::as_str);
            node_types.push(tag);
            if let Entry::Vacant(slot) = required.entry(tag) {
                slot.insert(required_names(tag, &registry, &layouts, &mut budget)?);
            }
        }
        let mut matched: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
        let mut named = BTreeSet::new();
        for (index, node) in nodes.iter().enumerate() {
            let parent = node.parent.map_or(0, |p| p as usize + 1);
            let parent_type = node_types
                .get(parent)
                .ok_or(RuntimeError::Invalid("layout parent outside outline"))?;
            if required[parent_type].contains(node.label.as_str()) {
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

fn required_names<'a>(
    tag: &str,
    registry: &Registry<'_>,
    layouts: &'a BTreeMap<String, Layout>,
    budget: &mut usize,
) -> Result<BTreeSet<&'a str>, RuntimeError> {
    let mut pending = vec![tag];
    let mut visited = BTreeSet::new();
    let mut names = BTreeSet::new();
    while let Some(owner) = pending.pop() {
        spend(budget, 1)?;
        if visited.insert(owner) {
            if let Some(layout) = layouts.get(owner) {
                for child in &layout.children {
                    spend(budget, size_of::<&str>())?;
                    names.insert(child.as_str());
                }
            }
            if let Some(bases) = registry.bases.get(owner) {
                pending.extend(bases);
            }
        }
    }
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

    fn node(kind: &str, parent: Option<u32>) -> Node {
        Node {
            parent,
            kind: kind.into(),
            label: kind.into(),
            span: ByteRange { start: 0, end: 0 },
            label_ranges: Vec::new(),
        }
    }

    #[test]
    fn checks_direct_children_of_the_refined_type_and_its_bases() -> Result<(), RuntimeError> {
        let tags = Tags {
            declarations: vec![
                Declaration {
                    name: "section".into(),
                    bases: vec!["root".into()],
                    members: vec![],
                },
                Declaration {
                    name: "review".into(),
                    bases: vec!["section".into()],
                    members: vec![],
                },
            ],
            types: BTreeMap::from([(1, "review".into())]),
            ..Tags::default()
        };
        let mut nodes = vec![node("item", None), node("body", Some(0))];
        assert_eq!(
            tags.declared_names(vec![layout()], &nodes)?,
            BTreeSet::from([2])
        );
        nodes[1].parent = None;
        assert!(tags.declared_names(vec![layout()], &nodes).is_err());
        nodes[1].parent = Some(0);
        nodes.push(node("body", Some(0)));
        assert!(tags.declared_names(vec![layout()], &nodes).is_err());
        Ok(())
    }
}
