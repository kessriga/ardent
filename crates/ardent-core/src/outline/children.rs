use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;

use crate::tags::{NODE, ROOT};

use super::{Node, Outline, fingerprint, named_segment, parent_path};

impl Node {
    /// The intrinsic outline label, without the position Ardent adds to distinguish equal siblings.
    pub fn name(&self) -> &str {
        parent_path(&self.path)
            .and_then(|parent| self.numbered_name(parent))
            .map_or(&self.label, |(name, _, _)| name)
    }

    /// Project tag children have no corresponding source syntax.
    pub fn source_range(&self) -> Option<Range<usize>> {
        (!matches!(self.type_tag.as_str(), NODE | ROOT)).then(|| self.range.clone())
    }
    /// Match the numbered label and the unescaped position suffix in its node path.
    fn numbered_name(&self, parent: &str) -> Option<(&str, &str, &str)> {
        let (name, position) = self.label.rsplit_once('.')?;
        if position.is_empty()
            || position.starts_with('0')
            || !position.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let base = self.path.strip_suffix(&self.label[name.len()..])?;
        (base.get(parent.len() + 1..)? == named_segment(name)).then_some((name, base, position))
    }

    fn first_repeated_name(&self) -> Option<(&str, &str)> {
        if !self.label.ends_with(".1") {
            return None;
        }
        let (name, base, _) = self.numbered_name(parent_path(&self.path)?)?;
        Some((name, base))
    }

    fn supplies_group_name(&self, name: &str) -> bool {
        self.named_sibling.unwrap_or(name != self.kind)
    }
}

impl Outline {
    /// Index the named direct children of a parent. Supply child indices in document order, including hidden nodes.
    pub fn named_children(
        &self,
        parent: usize,
        direct_children: impl IntoIterator<Item = usize>,
    ) -> BTreeMap<&str, Vec<usize>> {
        let mut children = BTreeMap::<_, Vec<_>>::new();
        let Some(owner) = self.nodes.get(parent) else {
            return children;
        };
        let separator = if parent == 0 { '#' } else { '/' };
        let mut named_groups = HashSet::new();
        for index in direct_children {
            let Some(child) = self.nodes.get(index) else {
                continue;
            };
            let Some(segment) = child
                .path
                .strip_prefix(&owner.path)
                .and_then(|path| path.strip_prefix(separator))
            else {
                continue;
            };
            let name = if let Some((name, _, position)) = child.numbered_name(&owner.path) {
                if position == "1" && child.supplies_group_name(name) {
                    named_groups.insert(name);
                }
                if !named_groups.contains(name) {
                    continue;
                }
                name
            } else if segment == named_segment(&child.label) {
                &child.label
            } else {
                continue;
            };
            children.entry(name).or_default().push(index);
        }
        children
    }

    /// Older caches cannot distinguish an anonymous group from a written name equal to the node kind.
    pub fn needs_name_rescan(&self) -> bool {
        self.nodes.iter().any(|node| {
            node.named_sibling.is_none()
                && node
                    .first_repeated_name()
                    .is_some_and(|(name, _)| name == node.kind)
        })
    }

    /// Append required direct children after each node’s source children. The callback also sees newly supplied nodes,
    /// so an anchored assignment can contribute children to one of them. A failed expansion leaves the outline intact.
    pub fn add_required_children<'a>(
        &mut self,
        required: impl Fn(&Node) -> Vec<&'a str>,
    ) -> Result<(), &'static str> {
        let paths: HashSet<_> = self.nodes.iter().map(|n| n.path.as_str()).collect();
        let mut ends = HashMap::<&str, usize>::new();
        let mut additions = BTreeMap::<usize, Vec<Node>>::new();
        let mut missing = MissingChildren::new(paths, &self.nodes);
        for (i, node) in self.nodes.iter().enumerate().rev() {
            let end = ends.remove(node.path.as_str()).unwrap_or(i + 1);
            if let Some(parent) = parent_path(&node.path) {
                ends.entry(parent).or_insert(end);
            }
            let mut pending: Vec<_> = missing
                .for_node(node, i == 0, required(node))?
                .into_iter()
                .rev()
                .map(|n| (n, 1))
                .collect();
            while let Some((child, depth)) = pending.pop() {
                if depth > 256 {
                    return Err("required children exceed the outline nesting limit");
                }
                pending.extend(
                    missing
                        .for_node(&child, false, required(&child))?
                        .into_iter()
                        .rev()
                        .map(|n| (n, depth + 1)),
                );
                additions.entry(end).or_default().push(child);
            }
        }
        if !additions.is_empty() {
            let mut nodes = Vec::with_capacity(
                self.nodes.len() + additions.values().map(Vec::len).sum::<usize>(),
            );
            for (i, node) in self.nodes.drain(..).enumerate() {
                nodes.push(node);
                if let Some(mut children) = additions.remove(&(i + 1)) {
                    nodes.append(&mut children);
                }
            }
            self.nodes = nodes;
        }
        Ok(())
    }
}

struct MissingChildren<'a> {
    existing: HashSet<&'a str>,
    empty_fingerprint: String,
    remaining_bytes: usize,
}

impl<'a> MissingChildren<'a> {
    fn new(mut paths: HashSet<&'a str>, nodes: &'a [Node]) -> Self {
        // A repeated source name can satisfy a declaration, even though its first path ends in ".1".
        for node in nodes {
            if let Some((name, base)) = node.first_repeated_name()
                && node.supplies_group_name(name)
            {
                paths.insert(base);
            }
        }
        Self {
            existing: paths,
            empty_fingerprint: fingerprint(&[], 0..0, &[]),
            remaining_bytes: 64 << 20,
        }
    }

    fn for_node(
        &mut self,
        parent: &Node,
        file: bool,
        names: Vec<&str>,
    ) -> Result<Vec<Node>, &'static str> {
        let separator = if file { '#' } else { '/' };
        let mut seen = HashSet::new();
        let mut children = Vec::new();
        for name in names {
            if !seen.insert(name) {
                continue;
            }
            let path = format!("{}{separator}{}", parent.path, named_segment(name));
            if self.existing.contains(path.as_str()) {
                continue;
            }
            let size = size_of::<Node>() + path.len() + name.len() + 32;
            self.remaining_bytes = self
                .remaining_bytes
                .checked_sub(size)
                .ok_or("required children exceed the outline size limit")?;
            children.push(Node {
                path,
                label: name.to_owned(),
                kind: "tag-child".into(),
                named_sibling: None,
                type_tag: NODE.into(),
                range: 0..0,
                fingerprint: self.empty_fingerprint.clone(),
            });
        }
        Ok(children)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outline::ScannedNode;

    #[test]
    fn only_a_written_or_declared_name_satisfies_a_required_child()
    -> Result<(), Box<dyn std::error::Error>> {
        let heading = |range, declared_name, label_ranges| ScannedNode {
            kind: "heading".into(),
            label: "heading".into(),
            range,
            declared_name,
            label_ranges,
            children: Vec::new(),
        };
        let source = b"#\n# heading";
        for (second, matched) in [
            (
                heading(2..11, false, std::iter::once(4..11).collect()),
                true,
            ),
            (heading(2..11, true, vec![]), true),
            (heading(2..11, false, vec![]), false),
        ] {
            let scanned = [heading(0..2, false, Vec::new()), second];
            let outline = Outline::build("test", "doc", source, &scanned);
            let yaml = crate::yaml::to_string(&outline)?;
            let mut cached: Outline = serde_saphyr::from_str(&yaml)?;
            assert!(!cached.needs_name_rescan());
            cached.add_required_children(|n| {
                if n.kind == "file" {
                    vec!["heading"]
                } else {
                    vec![]
                }
            })?;
            assert_eq!(
                cached.nodes.iter().any(|n| n.path == "doc#heading"),
                !matched
            );
            let named = cached.named_children(0, 1..cached.nodes.len());
            assert_eq!(
                named["heading"].as_slice(),
                if matched { &[1, 2][..] } else { &[3][..] }
            );
            let mut legacy = outline;
            legacy.nodes[1].named_sibling = None;
            assert!(legacy.needs_name_rescan());
        }
        Ok(())
    }

    #[test]
    fn resolves_numbered_escaped_names_and_only_named_groups() -> Result<(), &'static str> {
        fn scanned(kind: &str, name: &str) -> ScannedNode {
            ScannedNode {
                kind: kind.into(),
                label: name.into(),
                declared_name: false,
                range: 0..0,
                label_ranges: vec![],
                children: vec![],
            }
        }
        let name = r"part/#.1\";
        let mut section = scanned("section", "Section");
        section.children = vec![
            scanned("item", name),
            scanned("heading", "heading"),
            scanned("item", name),
            scanned("heading", "heading"),
            scanned("item", "heading.1"),
            scanned("paragraph", "paragraph"),
        ];
        let mut outline = Outline::build("demo", "dir/doc", &[], &[section, scanned("item", name)]);
        outline.add_required_children(|node| {
            if node.kind == "section" {
                vec![name, "heading"]
            } else {
                vec![]
            }
        })?;
        let children = outline.named_children(1, 2..outline.nodes.len());
        assert_eq!(outline.nodes[2].name(), name);
        assert_eq!(outline.nodes[4].name(), name);
        assert_eq!(outline.nodes[6].name(), "heading.1");
        assert_eq!(children[name], [2, 4]);
        assert_eq!(children["heading.1"], [6]);
        assert_eq!(children["heading"], [8]);
        assert_eq!(outline.nodes[8].kind, "tag-child");
        assert_eq!(outline.nodes[8].type_tag, NODE);
        assert!(!children.contains_key("paragraph"));
        assert_eq!(outline.named_children(0, [1, 9])[name], [9]);
        Ok(())
    }

    #[test]
    fn composed_children_keep_source_paths_and_preorder() -> Result<(), &'static str> {
        let scanned = |kind: &str| ScannedNode {
            kind: kind.into(),
            label: kind.into(),
            declared_name: kind == "body",
            range: 0..0,
            label_ranges: vec![],
            children: vec![],
        };
        let mut outline =
            Outline::build("demo", "doc", &[], &[scanned("body"), scanned("paragraph")]);
        outline.add_required_children(|n| match n.label.as_str() {
            "doc" => vec!["body", "review", "review"],
            "body" => vec!["note"],
            "review" => vec!["a/b"],
            _ => Vec::new(),
        })?;
        let paths: Vec<_> = outline.nodes.iter().map(|n| n.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "doc",
                "doc#body",
                "doc#body/note",
                "doc#paragraph.1",
                "doc#review",
                r"doc#review/a\/b"
            ]
        );
        assert_eq!(outline.nodes[1].source_range(), Some(0..0));
        assert_eq!(outline.nodes[2].source_range(), None);
        Ok(())
    }
}
