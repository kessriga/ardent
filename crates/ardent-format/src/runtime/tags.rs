//! Optional format declarations and typed values for one scan revision.
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

use crate::SourceRows;
use ardent_core::outline::Outline;
use ardent_core::properties::{NodeProperties, Property};
use ardent_core::tags::FormatTag;

use super::{CALL_FUEL, MAX_SOURCE_BYTES, Runtime, RuntimeError, node_edits};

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
    owners: BTreeMap<(usize, usize), String>,
}

impl Tags {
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
        for (index, tag) in tags.types {
            outline.nodes[index].type_tag = format!("{format}.{tag}");
        }
        Ok(outline)
    }

    pub(crate) fn source_rows(
        &mut self,
        format: &str,
        source: &[u8],
        count: usize,
        outline: Option<&Outline>,
    ) -> Result<SourceRows, RuntimeError> {
        let Some(mut tags) = self.tags(source, count)? else {
            if let Some(outline) = outline {
                Tags::default().check_revision(format, outline)?;
            }
            return Ok(SourceRows {
                properties: self.properties(source, count)?,
                ..SourceRows::default()
            });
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
        for (&node, rows) in &mut tags.rows {
            let mut names = BTreeSet::from(["name"]);
            let mut repeated = BTreeSet::new();
            for key in members.get(&node).into_iter().flatten() {
                if let Some((_, name)) = key.rsplit_once('.')
                    && !names.insert(name)
                {
                    repeated.insert(name);
                }
            }
            for (index, row) in rows.iter_mut().enumerate() {
                let owner = tags
                    .owners
                    .get_mut(&(node, index))
                    .ok_or(RuntimeError::Invalid("source value missing owner"))?;
                *owner = if owner == "root" {
                    format!("root.{}", row.name)
                } else {
                    format!("{format}.{owner}.{}", row.name)
                };
                if repeated.contains(row.name.as_str()) {
                    row.name.clone_from(owner);
                }
            }
        }
        let definitions = if outline.is_some() {
            self.descriptions(format, &registry)?
                .properties(format, &tags.declarations)?
        } else {
            BTreeMap::new()
        };
        Ok(SourceRows {
            definitions,
            properties: tags.rows,
            declarations: tags.owners,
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
        format: &str,
    ) -> Result<BTreeMap<String, FormatTag>, RuntimeError> {
        let declarations = self.tag_declarations()?;
        let registry = Registry::new(&declarations)?;
        let primary_edits = self.primary_property_edits(format, &registry)?;
        let descriptions = self.descriptions(format, &registry)?;
        let layouts = layouts::checked(self.tag_layouts()?, &registry)?;
        let mut types = BTreeMap::from([(
            format!("{format}.file"),
            FormatTag {
                description: descriptions.tag("file"),
                ..FormatTag::default()
            },
        )]);
        for decl in declarations {
            let properties = decl
                .members
                .into_iter()
                .map(|member| {
                    let definition = descriptions.member_definition(&decl.name, &member);
                    (member.name, definition)
                })
                .collect();
            let tags = decl
                .tags
                .into_iter()
                .map(|tag| format!("{format}.{tag}"))
                .collect();
            types.insert(
                format!("{format}.{}", decl.name),
                FormatTag {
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
            tag.allow_custom_children = layout.allow_custom_children;
            tag.allow_custom_properties = layout.allow_custom_properties;
        }
        self.add_node_edits(format, &mut types)?;
        for (tag, edit) in primary_edits {
            node_edits::install_primary_edit(&mut types, &tag, edit)?;
        }
        self.add_create_grants(format, &mut types)?;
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
}

pub(super) fn segment(name: &str) -> bool {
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
        };
        let mut remaining = BTreeMap::new();
        let mut children = BTreeMap::<&str, Vec<&str>>::new();
        for decl in declarations {
            let name = decl.name.as_str();
            if !segment(name)
                || matches!(name, "root" | "tag")
                || registry.members.contains_key(name)
            {
                return Err(RuntimeError::Invalid(
                    "invalid or duplicate format tag declaration",
                ));
            }
            let mut members = BTreeMap::new();
            for member in &decl.members {
                if !segment(&member.name)
                    || matches!(member.name.as_str(), "type" | "tags")
                    || members
                        .insert(member.name.as_str(), (member.kind, member.inline))
                        .is_some()
                {
                    return Err(RuntimeError::Invalid(
                        "invalid or duplicate format member declaration",
                    ));
                }
            }
            let tags: BTreeSet<_> = decl.tags.iter().map(String::as_str).collect();
            if tags.len() != decl.tags.len() {
                return Err(RuntimeError::Invalid("duplicate contributing format tag"));
            }
            for tag in &tags {
                children.entry(*tag).or_default().push(name);
            }
            remaining.insert(name, tags.len());
            registry.members.insert(name, members);
            registry
                .contributors
                .insert(name, decl.tags.iter().map(String::as_str).collect());
            registry.ordered_members.insert(name, &decl.members);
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
            .filter(|s| self.members.contains_key(s))
        else {
            return Ok(None);
        };
        if key == "root.name" {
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
        if owner == "root" {
            return Ok(true);
        }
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
        if !registry.members.contains_key(group.tag.as_str()) || result.types.contains_key(&index) {
            return Err(RuntimeError::Invalid(
                "unknown type tag or duplicate tag group",
            ));
        }
        let mut rows = Vec::new();
        let mut used = BTreeSet::new();
        for field in group.fields {
            if !registry.includes(&group.tag, &field.owner, &mut work)? {
                return Err(RuntimeError::Invalid(
                    "source value belongs to an unrelated tag",
                ));
            }
            let (kind, inline) = if field.owner == "root" && field.name == "name" {
                (ValueType::Text, false)
            } else {
                registry
                    .members
                    .get(field.owner.as_str())
                    .and_then(|members| members.get(field.name.as_str()))
                    .copied()
                    .ok_or(RuntimeError::Invalid("source value has no declaration"))?
            };
            if !used.insert((field.owner.clone(), field.name.clone())) {
                return Err(RuntimeError::Invalid("duplicate source property value"));
            }
            result.owners.insert((index, rows.len()), field.owner);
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
            decl("base", &[], true),
            decl("derived", &["base"], true),
            decl("other", &[], true),
        ];
        let registry = Registry::new(&declarations)?;
        let mut budget = MAX_SOURCE_BYTES;
        let mut select =
            |tag, key: &str| registry.primary_property("demo", tag, key.into(), &mut budget);
        for key in ["root.name", "demo.base.priority", "demo.derived.priority"] {
            assert_eq!(
                select("derived", key)?.action,
                PrimaryAction::SetProperty(key.into())
            );
        }
        for key in ["priority", "demo.other.priority", "demo.base.missing"] {
            assert!(select("derived", key).is_err());
        }
        assert!(select("absent", "root.name").is_err());
        let mut tags = [("demo.derived".into(), FormatTag::default())].into();
        let body = NodeEditDeclaration {
            action: PrimaryAction::SetContents,
            editor: ArgumentEditor::Multiline,
        };
        node_edits::install_primary_edit(&mut tags, "demo.derived", body.clone())?;
        assert!(
            node_edits::install_primary_edit(
                &mut tags,
                "demo.derived",
                select("derived", "demo.base.priority")?
            )
            .is_err()
        );
        assert_eq!(tags["demo.derived"].edit_action.as_ref(), Some(&body));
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
        assert_eq!(tags.owners[&(1, 0)], "issue");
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
        } = runtime.source_rows("markdown", source, outline.nodes.len(), Some(&outline))?;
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
            ["markdown.checkbox.checked", "markdown.checkbox.text"]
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
        outline.nodes[3].type_tag = "markdown.item".into();
        assert!(
            runtime
                .source_rows("markdown", source, outline.nodes.len(), Some(&outline))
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
        let rows = runtime.source_rows("rust", source, outline.nodes.len(), Some(&outline))?;
        assert_eq!(
            rows.members[&1],
            ["rust.vis-item.visibility", "rust.fn.return-type"]
        );
        assert_eq!(rows.declarations, [((1, 0), "root.name".to_owned())].into());
        assert_eq!(rows.properties[&1][0].value, "private");
        let schema = runtime.tag_definitions("rust")?;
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
        assert!(!schema["rust.fn"].allow_custom_children);
        assert!(!schema["rust.fn"].allow_custom_properties);
        assert_eq!(
            schema["rust.vis-item"].properties["visibility"],
            MemberDefinition::Detailed {
                kind: CoreType::String,
                inline: true,
                show_when_empty: None,
                description: Some("The visibility modifier written on the declaration.".into()),
                required: false,
                allowed_values: None,
            }
        );
        assert!(schema["rust.file"].tags.is_empty());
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
        let schema = runtime.tag_definitions("demo")?;
        assert!(schema["demo.file"].children.is_empty());
        assert!(!schema["demo.file"].allow_custom_children);
        assert!(!schema["demo.file"].allow_custom_properties);
        assert_eq!(outline.nodes[0].type_tag, "demo.file");
        assert_eq!(outline.nodes[1].type_tag, "demo.text");
        assert!(
            runtime
                .source_rows("demo", b"existing", 2, Some(&outline))?
                .properties
                .is_empty()
        );
        Ok(())
    }
}
