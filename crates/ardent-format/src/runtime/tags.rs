//! Optional format declarations and typed values for one scan revision.
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

use crate::SourceRows;
use ardent_core::outline::Outline;
use ardent_core::properties::{NodeProperties, Property};
use ardent_core::tags::{FormatTag, TagDefinitions};

use super::{CALL_FUEL, MAX_SOURCE_BYTES, Runtime, RuntimeError, TagNamespace};

wasmtime::component::bindgen!({ path: "../../wit", world: "source-tags" });
use exports::ardent::format::node_tags::{Declaration, Group, Member, Value, ValueType};

mod boolean_markers;
mod descriptions;
mod layouts;
mod primary_edits;

#[derive(Default)]
pub(super) struct Tags {
    declarations: Vec<Declaration>,
    types: BTreeMap<usize, String>,
    rows: NodeProperties,
    owners: BTreeMap<(usize, usize), FieldOwner>,
}

#[derive(Debug, PartialEq)]
enum FieldOwner {
    Format(String),
    Builtin(&'static str),
}

impl Tags {
    fn qualify_rows(
        &mut self,
        format: &str,
        members: &BTreeMap<usize, Vec<String>>,
    ) -> Result<BTreeMap<(usize, usize), String>, RuntimeError> {
        let mut declarations = BTreeMap::new();
        for (&node, rows) in &mut self.rows {
            let mut names = BTreeSet::from(["name"]);
            let mut repeated = BTreeSet::new();
            for key in members.get(&node).into_iter().flatten() {
                // An absent built-in content value must not qualify a legacy format row.
                if key != "system.node.content"
                    && let Some((_, name)) = key.rsplit_once('.')
                    && !names.insert(name)
                {
                    repeated.insert(name);
                }
            }
            if rows
                .iter()
                .filter(|row| row.name == "content")
                .nth(1)
                .is_some()
            {
                repeated.insert("content");
            }
            for (index, row) in rows.iter_mut().enumerate() {
                let key = match self.owners.get(&(node, index)) {
                    Some(FieldOwner::Format(owner)) => format!("{format}.{owner}.{}", row.name),
                    Some(FieldOwner::Builtin(key)) => (*key).to_owned(),
                    None => return Err(RuntimeError::Invalid("source value missing owner")),
                };
                if repeated.contains(row.name.as_str()) {
                    row.name.clone_from(&key);
                }
                declarations.insert((node, index), key);
            }
        }
        Ok(declarations)
    }

    fn check_revision(&self, format: &str, outline: &Outline) -> Result<(), RuntimeError> {
        for (index, node) in outline.nodes.iter().enumerate() {
            let tag = self.types.get(&index).map(String::as_str);
            if node
                .type_tag
                .strip_prefix(format)
                .and_then(|s| s.strip_prefix('.'))
                != Some(tag.unwrap_or(&node.kind))
            {
                return Err(RuntimeError::Invalid(
                    "source tag differs from the current outline",
                ));
            }
        }
        Ok(())
    }
}

impl Runtime {
    pub(crate) fn outline(
        &mut self,
        format: &str,
        path: &str,
        source: &[u8],
    ) -> Result<Outline, RuntimeError> {
        let nodes = self.scan_nodes(source, CALL_FUEL)?;
        let tags = self.tags(source, nodes.len() + 1)?.unwrap_or_default();
        let named = tags.declared_names(self.tag_layouts()?, &nodes)?;
        let scanned = super::nodes::tree(nodes, path, source.len(), &named)?;
        let mut outline = Outline::build(format, path, source, &scanned);
        for (index, node) in outline.nodes.iter_mut().enumerate() {
            if let Some(tag) = tags.types.get(&index) {
                node.type_tag = format!("{format}.{tag}");
            } else if !segment(&node.kind) {
                return Err(RuntimeError::Invalid(
                    "node kind must be a local tag name when used as a type",
                ));
            }
        }
        Ok(outline)
    }

    pub(crate) fn source_rows(
        &mut self,
        names: TagNamespace<'_>,
        source: &[u8],
        count: usize,
        outline: Option<&Outline>,
    ) -> Result<SourceRows, RuntimeError> {
        let format = names.name;
        let Some(mut tags) = self.tags(source, count)? else {
            if let Some(outline) = outline {
                Tags::default().check_revision(format, outline)?;
            }
            let mut rows = SourceRows {
                properties: self.properties(source, count)?,
                ..SourceRows::default()
            };
            if let Some(outline) = outline {
                let registry = Registry::new(&[])?;
                rows.members = registry.members_for_nodes(
                    format,
                    outline
                        .nodes
                        .iter()
                        .enumerate()
                        .map(|(i, n)| (i, n.kind.as_str())),
                )?;
                if let Some(content) =
                    TagDefinitions::default().property_definition("system.node.content")
                {
                    rows.definitions
                        .insert("system.node.content".into(), content);
                }
            }
            return Ok(rows);
        };
        let registry = Registry::new(&tags.declarations)?;
        let members = match outline {
            Some(outline) => {
                tags.check_revision(format, outline)?;
                let nodes = outline.nodes.iter().enumerate().map(|(index, node)| {
                    (
                        index,
                        tags.types
                            .get(&index)
                            .map_or(node.kind.as_str(), String::as_str),
                    )
                });
                registry.members_for_nodes(format, nodes)?
            }
            None => registry
                .members_for_nodes(format, tags.types.iter().map(|(&i, tag)| (i, tag.as_str())))?,
        };
        let definitions = if outline.is_some() {
            let mut definitions = self
                .descriptions(names, &registry)?
                .properties(format, &tags.declarations)?;
            if let Some(content) =
                TagDefinitions::default().property_definition("system.node.content")
            {
                definitions.insert("system.node.content".into(), content);
            }
            definitions
        } else {
            BTreeMap::new()
        };
        let declarations = tags.qualify_rows(format, &members)?;
        Ok(SourceRows {
            definitions,
            properties: tags.rows,
            declarations,
            members,
        })
    }

    pub(super) fn tag_declarations(&mut self) -> Result<Vec<Declaration>, RuntimeError> {
        self.call(|i| {
            if i.component
                .get_export_index(&mut i.store, None, "ardent:format/node-tags@0.1.0")
                .is_none()
            {
                return Ok(Vec::new());
            }
            let bindings = SourceTags::new(&mut i.store, &i.component)?;
            i.prepare()?;
            i.store.set_fuel(CALL_FUEL)?;
            bindings
                .ardent_format_node_tags()
                .call_declarations(&mut i.store)
        })
    }

    pub(crate) fn tag_definitions(
        &mut self,
        names: TagNamespace<'_>,
    ) -> Result<BTreeMap<String, FormatTag>, RuntimeError> {
        let format = names.name;
        let declarations = self.tag_declarations()?;
        let registry = Registry::new(&declarations)?;
        let primary_edits = self.primary_property_edits(names, &registry)?;
        let descriptions = self.descriptions(names, &registry)?;
        let layouts = layouts::checked(self.tag_layouts()?, &registry)?;
        let mut types = BTreeMap::from([(
            format!("{format}.file"),
            FormatTag {
                description: descriptions.tag("file"),
                ..FormatTag::default()
            },
        )]);
        for decl in &declarations {
            let properties = decl
                .members
                .iter()
                .map(|member| {
                    let definition = descriptions.member_definition(&decl.name, member);
                    (member.name.clone(), definition)
                })
                .collect();
            let tags = registry.contributors[decl.name.as_str()]
                .iter()
                .map(|tag| format!("{format}.{tag}").into())
                .collect();
            types.insert(
                format!("{format}.{}", decl.name),
                FormatTag {
                    is_node: !registry.mixins.contains(decl.name.as_str()),
                    tags,
                    properties,
                    description: descriptions.tag(&decl.name),
                    ..FormatTag::default()
                },
            );
        }
        for (name, layout) in layouts {
            let tag = types
                .get_mut(&format!("{format}.{name}"))
                .ok_or(RuntimeError::Invalid("layout for an unknown format tag"))?;
            tag.child_types = layout
                .child_types
                .into_iter()
                .map(|(child, ty)| (child, format!("{format}.{ty}")))
                .collect();
            let layout = layout.declaration;
            tag.children = layout.children;
            tag.show_when_empty = layout.show_when_empty;
            tag.empty_spelling = layout.empty_spelling;
            // The v0.1 layout ABI has two permissions. A partial grant remains closed.
            tag.is_final = !(layout.allow_custom_children && layout.allow_custom_properties);
        }
        for (tag, edit) in primary_edits {
            primary_edits::install_primary_edit(&mut types, &tag, edit)?;
        }
        self.add_create_grants(names, &mut types)?;
        self.add_receipts(format, &mut types)?;
        self.add_property_grants(format, &mut types)?;
        self.add_boolean_markers(format, &mut types)?;
        Ok(types)
    }

    pub(super) fn tags(
        &mut self,
        source: &[u8],
        outline_len: usize,
    ) -> Result<Option<Tags>, RuntimeError> {
        if source.len() > MAX_SOURCE_BYTES {
            return Err(RuntimeError::Invalid("source exceeds tag input limit"));
        }
        let result = self.call(|i| {
            if i.component
                .get_export_index(&mut i.store, None, "ardent:format/node-tags@0.1.0")
                .is_none()
            {
                return Ok(None);
            }
            let bindings = SourceTags::new(&mut i.store, &i.component)?;
            let tags = bindings.ardent_format_node_tags();
            i.prepare()?;
            i.store.set_fuel(CALL_FUEL)?;
            let declarations = tags.call_declarations(&mut i.store)?;
            i.store.set_fuel(CALL_FUEL)?;
            Ok(Some((
                declarations,
                tags.call_values(&mut i.store, source)?,
            )))
        })?;
        let Some((declarations, groups)) = result else {
            return Ok(None);
        };
        let groups =
            groups.map_err(|reason| RuntimeError::Failure(super::diagnostic::summary(reason)))?;
        let mut tags = validate(&declarations, groups, outline_len)?;
        tags.declarations = declarations;
        Ok(Some(tags))
    }
}

type Members<'a> = BTreeMap<&'a str, (ValueType, bool)>;

pub(super) struct Registry<'a> {
    members: BTreeMap<&'a str, Members<'a>>,
    contributors: BTreeMap<&'a str, Vec<&'a str>>,
    ordered_members: BTreeMap<&'a str, &'a [Member]>,
    mixins: BTreeSet<&'a str>,
}

pub(crate) fn segment(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

impl<'a> Registry<'a> {
    pub(super) fn new(declarations: &'a [Declaration]) -> Result<Self, RuntimeError> {
        let mut registry = Self {
            members: BTreeMap::new(),
            contributors: BTreeMap::new(),
            ordered_members: BTreeMap::new(),
            mixins: BTreeSet::new(),
        };
        let mut remaining = BTreeMap::new();
        let mut children = BTreeMap::<&str, Vec<&str>>::new();
        for decl in declarations {
            let name = decl.name.as_str();
            if !segment(name) || registry.members.contains_key(name) {
                return Err(RuntimeError::Invalid(
                    "invalid or duplicate format tag declaration",
                ));
            }
            let mut members = BTreeMap::new();
            for member in &decl.members {
                if !segment(&member.name)
                    || matches!(member.name.as_str(), "base" | "tags")
                    || members
                        .insert(member.name.as_str(), (member.kind, member.inline))
                        .is_some()
                {
                    return Err(RuntimeError::Invalid(
                        "invalid or duplicate format member declaration",
                    ));
                }
            }
            let mut tags: BTreeSet<_> = decl.tags.iter().map(String::as_str).collect();
            if tags.len() != decl.tags.len() {
                return Err(RuntimeError::Invalid("duplicate contributing format tag"));
            }
            let node = tags.remove("#system.node");
            if tags.remove("#system.tag") {
                if node || name == "file" {
                    return Err(RuntimeError::Invalid("incompatible format prototype"));
                }
                registry.mixins.insert(name);
            }
            for tag in &tags {
                children.entry(*tag).or_default().push(name);
            }
            remaining.insert(name, tags.len());
            registry.members.insert(name, members);
            registry.contributors.insert(
                name,
                decl.tags
                    .iter()
                    .map(String::as_str)
                    .filter(|tag| tags.contains(tag))
                    .collect(),
            );
            registry.ordered_members.insert(name, &decl.members);
        }
        if registry.mixins.iter().any(|tag| {
            registry.contributors[tag]
                .iter()
                .any(|parent| !registry.mixins.contains(parent))
        }) {
            return Err(RuntimeError::Invalid(
                "a format mixin cannot inherit a structural node type",
            ));
        }
        if let Entry::Vacant(slot) = registry.members.entry("file") {
            slot.insert(Members::new());
            remaining.insert("file", 0);
        }
        let mut ready: Vec<_> = remaining
            .iter()
            .filter_map(|(&name, &count)| (count == 0).then_some(name))
            .collect();
        while let Some(tag) = ready.pop() {
            for child in children.remove(tag).unwrap_or_default() {
                if let Some(count) = remaining.get_mut(child) {
                    *count -= 1;
                    if *count == 0 {
                        ready.push(child);
                    }
                }
            }
        }
        if remaining.values().any(|count| *count > 0) {
            return Err(RuntimeError::Invalid(
                "unknown contributor or cycle in format tag declarations",
            ));
        }
        Ok(registry)
    }

    pub(super) fn draft_property(
        &self,
        format: &str,
        node_type: &str,
        key: &str,
        budget: &mut usize,
    ) -> Result<Option<ardent_core::tags::ValueType>, RuntimeError> {
        use ardent_core::tags::ValueType as Core;
        let Some(tag) = node_type
            .strip_prefix(format)
            .and_then(|s| s.strip_prefix('.'))
            .filter(|s| self.members.contains_key(s) && !self.mixins.contains(s))
        else {
            return Ok(None);
        };
        if matches!(key, "system.root.name" | "system.node.content") {
            return Ok(Some(Core::String));
        }
        let Some((owner, name)) = key
            .strip_prefix(format)
            .and_then(|s| s.strip_prefix('.'))
            .and_then(|s| s.rsplit_once('.'))
        else {
            return Ok(None);
        };
        if !self.includes(tag, owner, budget)? {
            return Ok(None);
        }
        Ok(self
            .members
            .get(owner)
            .and_then(|m| m.get(name))
            .map(|(kind, _)| match kind {
                ValueType::Text => Core::String,
                ValueType::Integer => Core::Integer,
                ValueType::Number => Core::Number,
                ValueType::Boolean => Core::Boolean,
            }))
    }

    fn members_for_nodes<'n>(
        &self,
        format: &str,
        nodes: impl Iterator<Item = (usize, &'n str)>,
    ) -> Result<BTreeMap<usize, Vec<String>>, RuntimeError> {
        let mut members = BTreeMap::new();
        let mut cache: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        let mut budget = MAX_SOURCE_BYTES;
        for (index, tag) in nodes {
            if self.mixins.contains(tag) {
                return Err(RuntimeError::Invalid(
                    "a source node cannot have a mixin as its type",
                ));
            }
            let keys = match cache.entry(tag) {
                Entry::Vacant(slot) => slot.insert(self.member_keys(format, tag, &mut budget)?),
                Entry::Occupied(slot) => slot.into_mut(),
            };
            if !keys.is_empty() {
                for key in keys.iter() {
                    spend(&mut budget, key.len() + size_of::<String>())?;
                }
                members.insert(index, keys.clone());
            }
        }
        Ok(members)
    }

    fn member_keys(
        &self,
        format: &str,
        tag: &str,
        budget: &mut usize,
    ) -> Result<Vec<String>, RuntimeError> {
        let mut keys = Vec::new();
        if !self.mixins.contains(tag) {
            keys.push("system.node.content".to_owned());
        }
        self.visit_tags(tag, budget, |owner, budget| {
            for member in self
                .ordered_members
                .get(owner)
                .into_iter()
                .flat_map(|members| members.iter())
            {
                spend(
                    budget,
                    format.len() + owner.len() + member.name.len() + 2 + size_of::<String>(),
                )?;
                keys.push(format!("{format}.{owner}.{}", member.name));
            }
            Ok(())
        })?;
        Ok(keys)
    }

    fn visit_tags(
        &self,
        tag: &str,
        budget: &mut usize,
        mut visit: impl FnMut(&str, &mut usize) -> Result<(), RuntimeError>,
    ) -> Result<(), RuntimeError> {
        let mut seen = BTreeSet::new();
        let mut pending = vec![(tag, false)];
        while let Some((owner, contributors_visited)) = pending.pop() {
            spend(budget, 1)?;
            if contributors_visited {
                visit(owner, budget)?;
            } else if seen.insert(owner) {
                pending.push((owner, true));
                if let Some(tags) = self.contributors.get(owner) {
                    pending.extend(tags.iter().rev().map(|tag| (*tag, false)));
                }
            }
        }
        Ok(())
    }

    fn includes(&self, tag: &str, owner: &str, work: &mut usize) -> Result<bool, RuntimeError> {
        let mut pending = vec![tag];
        let mut seen = BTreeSet::new();
        while let Some(current) = pending.pop() {
            spend(work, 1)?;
            if current == owner {
                return Ok(true);
            }
            if seen.insert(current)
                && let Some(tags) = self.contributors.get(current)
            {
                pending.extend(tags.iter().copied());
            }
        }
        Ok(false)
    }
}

fn spend(budget: &mut usize, amount: usize) -> Result<(), RuntimeError> {
    *budget = budget
        .checked_sub(amount)
        .ok_or(RuntimeError::Invalid("format tag work limit exceeded"))?;
    Ok(())
}

fn display(value: Value, kind: ValueType) -> Result<String, RuntimeError> {
    match (value, kind) {
        (Value::Boolean(v), ValueType::Boolean) => Ok(v.to_string()),
        (Value::Integer(v), ValueType::Integer) => Ok(v.to_string()),
        (Value::Number(v), ValueType::Number) if v.is_finite() => Ok(v.to_string()),
        (Value::Text(v), ValueType::Text) => Ok(v),
        _ => Err(RuntimeError::Invalid(
            "source value disagrees with its declared type",
        )),
    }
}

fn validate(
    declarations: &[Declaration],
    groups: Vec<Group>,
    outline_len: usize,
) -> Result<Tags, RuntimeError> {
    let registry = Registry::new(declarations)?;
    let mut result = Tags::default();
    let mut work = MAX_SOURCE_BYTES;
    for group in groups {
        let index = group.node as usize;
        if index >= outline_len.saturating_sub(1) {
            return Err(RuntimeError::Invalid("tag node outside outline"));
        }
        let index = index + 1;
        if !registry.members.contains_key(group.tag.as_str())
            || registry.mixins.contains(group.tag.as_str())
            || result.types.contains_key(&index)
        {
            return Err(RuntimeError::Invalid(
                "unknown base tag or duplicate tag group",
            ));
        }
        let mut rows = Vec::new();
        let mut used = BTreeSet::new();
        for field in group.fields {
            let local = registry
                .members
                .get(field.owner.as_str())
                .and_then(|m| m.get(field.name.as_str()));
            let (owner, (kind, inline)) = match (field.owner.as_str(), field.name.as_str(), local) {
                ("system.root", "name", _) => (
                    FieldOwner::Builtin("system.root.name"),
                    (ValueType::Text, false),
                ),
                (name, _, Some(member)) if registry.includes(&group.tag, name, &mut work)? => {
                    (FieldOwner::Format(field.owner.clone()), *member)
                }
                ("system.node", "content", _) => (
                    FieldOwner::Builtin("system.node.content"),
                    (ValueType::Text, false),
                ),
                _ => {
                    return Err(RuntimeError::Invalid(
                        "source value has no applicable declaration",
                    ));
                }
            };
            if !used.insert((field.owner.clone(), field.name.clone())) {
                return Err(RuntimeError::Invalid("duplicate source property value"));
            }
            result.owners.insert((index, rows.len()), owner);
            rows.push(Property {
                name: field.name,
                value: display(field.data, kind)?,
                inline,
            });
        }
        result.rows.insert(index, rows);
        result.types.insert(index, group.tag);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::tags::{MemberDefinition, ValueType as CoreType};
    use exports::ardent::format::node_tags::Field;

    fn decl(name: &str, tags: &[&str], member: bool) -> Declaration {
        Declaration {
            name: name.into(),
            tags: tags.iter().copied().map(String::from).collect(),
            members: if member {
                vec![Member {
                    name: "priority".into(),
                    kind: ValueType::Integer,
                    inline: true,
                }]
            } else {
                Vec::new()
            },
        }
    }

    fn group(node: u32, owner: &str, data: Value) -> Group {
        Group {
            node,
            tag: "review".into(),
            fields: vec![Field {
                owner: owner.into(),
                name: "priority".into(),
                data,
            }],
        }
    }

    #[test]
    fn primary_property_must_belong_to_the_tag_and_cannot_override_its_other_primary_edit()
    -> Result<(), RuntimeError> {
        use ardent_core::actions::{ArgumentEditor, NodeEditDeclaration, PrimaryAction};

        let declarations = [
            decl("tag", &[], true),
            decl("derived", &["tag"], true),
            decl("root", &[], true),
        ];
        let registry = Registry::new(&declarations)?;
        let mut budget = MAX_SOURCE_BYTES;
        let mut select =
            |tag, key: &str| registry.primary_property("demo", tag, key.into(), &mut budget);
        for key in [
            "system.root.name",
            "demo.tag.priority",
            "demo.derived.priority",
        ] {
            assert_eq!(
                select("derived", key)?.action,
                PrimaryAction::SetProperty(key.into())
            );
        }
        for key in ["priority", "demo.root.priority", "demo.base.missing"] {
            assert!(select("derived", key).is_err());
        }
        assert!(select("absent", "system.root.name").is_err());
        let mut tags = [("demo.derived".into(), FormatTag::default())].into();
        let body = NodeEditDeclaration {
            action: PrimaryAction::SetProperty("system.node.content".into()),
            editor: ArgumentEditor::Multiline,
        };
        primary_edits::install_primary_edit(&mut tags, "demo.derived", body.clone())?;
        assert!(
            primary_edits::install_primary_edit(
                &mut tags,
                "demo.derived",
                select("derived", "demo.tag.priority")?
            )
            .is_err()
        );
        assert_eq!(tags["demo.derived"].edit_action.as_ref(), Some(&body));
        Ok(())
    }

    #[test]
    fn primary_edits_require_a_structural_type() -> Result<(), RuntimeError> {
        use ardent_core::actions::{ArgumentEditor, NodeEditDeclaration, PrimaryAction};

        let declarations = [decl("mixin", &["#system.tag"], true)];
        let registry = Registry::new(&declarations)?;
        let key = "demo.mixin.priority";
        let mixin = FormatTag {
            is_node: false,
            set_properties: vec![key.to_owned()],
            ..FormatTag::default()
        };
        let mut tags = BTreeMap::from([("demo.mixin".into(), mixin)]);
        let mut budget = MAX_SOURCE_BYTES;
        let primary_property =
            registry.primary_property("demo", "mixin", key.into(), &mut budget)?;
        for primary in [
            NodeEditDeclaration {
                action: PrimaryAction::SetProperty("system.node.content".into()),
                editor: ArgumentEditor::Multiline,
            },
            NodeEditDeclaration {
                action: PrimaryAction::SetProperty("system.root.name".into()),
                editor: ArgumentEditor::SingleLine,
            },
            primary_property,
        ] {
            assert!(primary_edits::install_primary_edit(&mut tags, "demo.mixin", primary).is_err());
        }
        assert!(tags["demo.mixin"].edit_action.is_none());
        assert_eq!(tags["demo.mixin"].set_properties, [key]);
        Ok(())
    }

    #[test]
    fn validates_owner_value_type_and_node_index() -> Result<(), RuntimeError> {
        let declarations = [
            decl("issue", &[], true),
            decl("review", &["issue"], false),
            decl("other", &[], true),
        ];
        let tags = validate(&declarations, vec![group(0, "issue", Value::Integer(3))], 2)?;
        assert_eq!(tags.owners[&(1, 0)], FieldOwner::Format("issue".into()));
        assert_eq!(tags.rows[&1][0].value, "3");
        for bad in [
            group(1, "issue", Value::Integer(3)),
            group(0, "other", Value::Integer(3)),
            group(0, "issue", Value::Boolean(true)),
        ] {
            assert!(validate(&declarations, vec![bad], 2).is_err());
        }
        let cycle = [decl("a", &["b"], false), decl("b", &["a"], false)];
        assert!(Registry::new(&cycle).is_err());
        for invalid in [&["root"][..], &["tag"], &["missing"], &["file", "file"]] {
            assert!(Registry::new(&[decl("issue", invalid, false)]).is_err());
        }
        Ok(())
    }

    #[test]
    fn wire_prototypes_preserve_contributors_and_restrict_content_to_nodes()
    -> Result<(), RuntimeError> {
        let declarations = [
            decl("scope", &["#system.tag"], true),
            decl("concrete", &["#system.node", "scope"], false),
            decl("legacy", &[], false),
        ];
        let registry = Registry::new(&declarations)?;
        assert_eq!(registry.contributors["concrete"], ["scope"]);
        assert!(registry.contributors["scope"].is_empty());
        let mut budget = MAX_SOURCE_BYTES;
        for tag in ["concrete", "file", "legacy"] {
            assert!(
                registry
                    .member_keys("demo", tag, &mut budget)?
                    .contains(&"system.node.content".into())
            );
            assert_eq!(
                registry.draft_property(
                    "demo",
                    &format!("demo.{tag}"),
                    "system.node.content",
                    &mut budget
                )?,
                Some(CoreType::String)
            );
        }
        assert!(
            registry
                .draft_property("demo", "demo.scope", "system.node.content", &mut budget)?
                .is_none()
        );
        assert!(
            registry
                .primary_property("demo", "scope", "system.node.content".into(), &mut budget)
                .is_err()
        );
        assert!(
            registry
                .primary_property(
                    "demo",
                    "concrete",
                    "system.node.content".into(),
                    &mut budget
                )
                .is_ok()
        );
        for invalid in [
            vec![decl("x", &["#system.node", "#system.tag"], false)],
            vec![decl("x", &["#system.node", "#system.node"], false)],
            vec![decl("x", &["#system.tag", "#system.tag"], false)],
            vec![decl("file", &["#system.tag"], false)],
            vec![
                decl("x", &["#system.tag", "n"], false),
                decl("n", &["#system.node"], false),
            ],
            vec![decl("x", &["#system.node", "unknown"], false)],
        ] {
            assert!(Registry::new(&invalid).is_err());
        }
        Ok(())
    }

    #[test]
    fn content_has_a_builtin_owner_and_preserves_a_reachable_legacy_local_owner()
    -> Result<(), RuntimeError> {
        let mut local = decl("node", &[], false);
        local.members.push(Member {
            name: "content".into(),
            kind: ValueType::Integer,
            inline: true,
        });
        let declarations = [
            local,
            decl("old", &["node"], false),
            decl("new", &["#system.node"], false),
            decl("scope", &["#system.tag"], false),
        ];
        let content = |tag: &str, owner: &str, data| Group {
            node: 0,
            tag: tag.into(),
            fields: vec![Field {
                owner: owner.into(),
                name: "content".into(),
                data,
            }],
        };
        let builtin = validate(
            &declarations,
            vec![content("new", "system.node", Value::Text("body".into()))],
            2,
        )?;
        assert_eq!(
            builtin.owners[&(1, 0)],
            FieldOwner::Builtin("system.node.content")
        );
        assert!(!builtin.rows[&1][0].inline);
        let legacy = validate(
            &declarations,
            vec![content("old", "node", Value::Integer(3))],
            2,
        )?;
        assert_eq!(legacy.owners[&(1, 0)], FieldOwner::Format("node".into()));
        assert!(legacy.rows[&1][0].inline);
        for invalid in [
            content("new", "system.node", Value::Integer(1)),
            content("new", "node", Value::Text("body".into())),
            content("scope", "system.node", Value::Text("body".into())),
        ] {
            assert!(validate(&declarations, vec![invalid], 2).is_err());
        }
        Ok(())
    }

    #[test]
    fn legacy_content_labels_change_only_when_the_builtin_value_collides()
    -> Result<(), RuntimeError> {
        let local = |name, tags: &[&str]| {
            let mut item = decl(name, tags, false);
            item.members.push(Member {
                name: "content".into(),
                kind: ValueType::Text,
                inline: false,
            });
            item
        };
        let declarations = [local("note", &[]), local("nested", &["note"])];
        let registry = Registry::new(&declarations)?;
        for (tag, owners, expected) in [
            ("note", vec!["note"], vec!["content"]),
            ("note", vec!["system.node"], vec!["content"]),
            (
                "note",
                vec!["note", "system.node"],
                vec!["demo.note.content", "system.node.content"],
            ),
            ("nested", vec!["note"], vec!["demo.note.content"]),
        ] {
            let group = Group {
                node: 0,
                tag: tag.into(),
                fields: owners
                    .iter()
                    .map(|&owner| Field {
                        owner: owner.into(),
                        name: "content".into(),
                        data: Value::Text(owner.into()),
                    })
                    .collect(),
            };
            let mut tags = validate(&declarations, vec![group], 2)?;
            let members = registry.members_for_nodes("demo", [(1, tag)].into_iter())?;
            let keys = tags.qualify_rows("demo", &members)?;
            let rows = &tags.rows[&1];
            assert_eq!(
                rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
                expected
            );
            for (index, row) in rows.iter().enumerate() {
                let key = if row.value == "system.node" {
                    "system.node.content"
                } else {
                    "demo.note.content"
                };
                assert_eq!(keys[&(1, index)], key);
            }
        }
        Ok(())
    }

    #[test]
    fn member_order_follows_tags_and_member_declaration_order() -> Result<(), RuntimeError> {
        let mut right = decl("right", &["shared"], true);
        right.members.insert(
            0,
            Member {
                name: "zulu".into(),
                kind: ValueType::Text,
                inline: false,
            },
        );
        let declarations = [
            decl("local", &["right", "left"], true),
            decl("left", &["shared"], true),
            decl("shared", &[], true),
            right,
        ];
        let registry = Registry::new(&declarations)?;
        let rows = registry.members_for_nodes("demo", [(2, "local")].into_iter())?;
        assert_eq!(
            rows[&2],
            [
                "system.node.content",
                "demo.shared.priority",
                "demo.right.zulu",
                "demo.right.priority",
                "demo.left.priority",
                "demo.local.priority"
            ]
        );
        Ok(())
    }

    #[test]
    fn packaged_tags_match_the_scan_revision() -> Result<(), RuntimeError> {
        let mut runtime =
            Runtime::compile(include_bytes!("../../../../plugins/markdown/format.wasm"))?;
        let source = b"### Three\n\n- [x] Done\n- [ ] Later\n- Plain\n\nTwo\n---\n";
        let mut outline = runtime.outline("markdown", "notes.md", source)?;
        let SourceRows {
            properties: rows,
            declarations,
            members,
            definitions,
        } = runtime.source_rows(
            TagNamespace {
                package: "markdown",
                name: "markdown",
            },
            source,
            outline.nodes.len(),
            Some(&outline),
        )?;
        let types: Vec<_> = outline.nodes.iter().map(|n| n.type_tag.as_str()).collect();
        assert_eq!(
            types,
            [
                "markdown.file",
                "markdown.heading",
                "markdown.list",
                "markdown.checkbox",
                "markdown.checkbox",
                "markdown.item",
                "markdown.heading"
            ]
        );
        assert_eq!(rows[&1][0].value, "3");
        assert_eq!(rows[&3][0].value, "true");
        assert_eq!(rows[&4][0].value, "false");
        assert_eq!(rows[&6][0].value, "2");
        assert_eq!(
            members[&3],
            ["system.node.content", "markdown.checkbox.checked"]
        );
        assert!(definitions["markdown.checkbox.checked"].required);
        assert_eq!(definitions["markdown.heading.level"].value_type, "Integer");
        assert!(!definitions["markdown.heading.level"].inline);
        assert_eq!(
            definitions["markdown.checkbox.checked"].value_type,
            "Boolean"
        );
        assert!(definitions["markdown.checkbox.checked"].inline);
        assert_eq!(
            definitions["markdown.checkbox.checked"]
                .description
                .as_deref(),
            Some("Whether the task marker is checked.")
        );
        assert_eq!(declarations[&(3, 0)], "markdown.checkbox.checked");
        assert_eq!(declarations[&(3, 1)], "system.node.content");
        assert_eq!(rows[&3][1].value, "Done");
        assert_eq!(definitions["system.node.content"].value_type, "String");
        outline.nodes[3].type_tag = "markdown.item".into();
        assert!(
            runtime
                .source_rows(
                    TagNamespace {
                        package: "markdown",
                        name: "markdown"
                    },
                    source,
                    outline.nodes.len(),
                    Some(&outline)
                )
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn unset_source_property_still_has_a_declaration() -> Result<(), RuntimeError> {
        let mut runtime = Runtime::compile(include_bytes!("../../../../plugins/rust/format.wasm"))?;
        let source = b"fn private() {}";
        let outline = runtime.outline("rust", "lib.rs", source)?;
        let scanned = runtime.scan("lib.rs", source)?;
        assert_eq!(Outline::build("rust", "lib.rs", source, &scanned), outline);
        assert!(
            !outline
                .nodes
                .iter()
                .any(|n| n.path == "lib.rs#fn private/return")
        );
        let rows = runtime.source_rows(
            TagNamespace {
                package: "rust",
                name: "rust",
            },
            source,
            outline.nodes.len(),
            Some(&outline),
        )?;
        assert_eq!(
            rows.members[&1],
            [
                "system.node.content",
                "rust.vis-item.visibility",
                "rust.fn.return-type"
            ]
        );
        let body = outline
            .nodes
            .iter()
            .position(|node| node.path == "lib.rs#fn private/body")
            .expect("written body");
        assert_eq!(
            rows.declarations,
            [
                ((1, 0), "system.root.name".to_owned()),
                ((body, 0), "system.node.content".to_owned()),
            ]
            .into()
        );
        assert_eq!(rows.properties[&1][0].value, "private");
        assert_eq!(rows.properties[&body][0].value, "");
        let schema = runtime.tag_definitions(TagNamespace {
            package: "rust",
            name: "rust",
        })?;
        assert_eq!(
            schema["rust.fn"].children,
            ["generic-params", "params", "where", "body"]
        );
        for part in ["generic-params", "params", "where", "body"] {
            assert_eq!(schema["rust.fn"].child_types[part], format!("rust.{part}"));
            assert_eq!(schema[&format!("rust.{part}")].show_when_empty, Some(false));
        }
        let predicate = &schema["rust.where-predicate"];
        assert!(predicate.tags.is_empty());
        assert!(predicate.properties.contains_key("declaration"));
        assert_eq!(
            predicate.description.as_deref(),
            Some("A predicate in the where clause of a function.")
        );
        assert_eq!(schema["rust.params"].empty_spelling.as_deref(), Some("()"));
        assert_eq!(schema["rust.body"].empty_spelling.as_deref(), Some("{}"));
        assert!(!schema.contains_key("rust.return"));
        assert!(schema["rust.fn"].is_final);
        assert_eq!(
            schema["rust.vis-item"].properties["visibility"],
            MemberDefinition::Detailed {
                default: None,
                formula: Default::default(),
                kind: CoreType::String.into(),
                inline: true,
                show_when_empty: None,
                description: Some("The visibility modifier written on the declaration.".into()),
                required: false,
                allowed_values: None,
            }
        );
        assert!(schema["rust.file"].tags.is_empty());
        assert!(schema["rust.file"].is_node);
        assert!(schema["rust.fn"].is_node);
        let visibility = &schema["rust.vis-item"];
        assert!(!visibility.is_node);
        assert!(visibility.edit_action.is_none());
        assert!(
            visibility
                .set_properties
                .iter()
                .any(|key| key == "rust.vis-item.visibility")
        );
        assert_eq!(
            schema["rust.fn"].description.as_deref(),
            Some("A function definition or signature.")
        );
        Ok(())
    }

    #[test]
    fn scanner_only_uses_the_installed_format_name() -> Result<(), RuntimeError> {
        let mut runtime = Runtime::compile(include_bytes!(
            "../../../ardent-cli/tests/components/test-scanner.wasm"
        ))?;
        let outline = runtime.outline("demo", "file", b"existing")?;
        let schema = runtime.tag_definitions(TagNamespace {
            package: "demo",
            name: "demo",
        })?;
        assert!(schema["demo.file"].children.is_empty());
        assert!(schema["demo.file"].is_final);
        assert_eq!(outline.nodes[0].type_tag, "demo.file");
        assert_eq!(outline.nodes[1].type_tag, "demo.text");
        assert!(
            runtime
                .source_rows(
                    TagNamespace {
                        package: "demo",
                        name: "demo"
                    },
                    b"existing",
                    2,
                    Some(&outline)
                )?
                .properties
                .is_empty()
        );
        Ok(())
    }
}
