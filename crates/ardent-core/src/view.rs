//! Stored view entries read from per-source YAML files. The host owns their anchors and the plugin owns their fields.

mod deleted;
mod resolve;

use crate::tags::local;
use std::collections::{BTreeSet, HashSet};

use indexmap::IndexMap;
use jiff::Timestamp;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_saphyr::DoubleQuoted;

use crate::outline::{Node, Outline};
use crate::tags::Members;
use crate::yaml::{self, ReadError};
pub use deleted::{DeletedSubtree, deleted_original_path};
pub use resolve::{AnchorIndex, ParentMoves, reference_ranges};

/// Field order is part of the view plugin interface.
pub type Fields = IndexMap<String, FieldValue>;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(untagged)]
pub enum FieldValue {
    Text(#[serde(serialize_with = "field_text")] String),
    Integer(i64),
    Unsigned(u64),
    Number(f64),
    Flag(bool),
    Texts(#[serde(serialize_with = "field_texts")] Vec<String>),
    Values(Vec<FieldValue>),
}

// The project reader also recognizes YAML 1.1 booleans. Keep these strings typed in views and recovery records.
fn field_text<S: Serializer>(text: &str, serializer: S) -> Result<S::Ok, S::Error> {
    if ["y", "n", "yes", "no", "on", "off"]
        .iter()
        .any(|word| text.eq_ignore_ascii_case(word))
    {
        DoubleQuoted(text).serialize(serializer)
    } else {
        serializer.serialize_str(text)
    }
}

fn field_texts<S: Serializer>(texts: &[String], serializer: S) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    struct Item<'a>(#[serde(serialize_with = "field_text")] &'a str);
    serializer.collect_seq(texts.iter().map(|text| Item(text)))
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ViewFile {
    #[serde(deserialize_with = "yaml::project_schema")]
    schema: u32,
    pub entries: Vec<ViewEntry>,
}

impl Default for ViewFile {
    fn default() -> Self {
        Self {
            schema: 1,
            entries: Vec::new(),
        }
    }
}

impl ViewFile {
    /// Insert only the new or moved entry, leaving all existing entries in their original order.
    pub fn insert_by_id(&mut self, entry: ViewEntry) {
        let at = self
            .entries
            .iter()
            .position(|other| other.id > entry.id)
            .unwrap_or(self.entries.len());
        self.entries.insert(at, entry);
    }

    pub fn from_yaml(text: &str) -> Result<Self, ReadError> {
        let mut view: Self = yaml::read_project_record(text)?;
        for entry in &mut view.entries {
            entry.properties.migrate_formulas(|_| false);
            entry
                .properties
                .migrate_requirements(local::OWNER, &mut entry.requires);
            for key in &entry.requires {
                if !local::name(key).is_some_and(|name| entry.properties.contains_key(name)) {
                    return Err(ReadError::Invalid(format!(
                        "invalid node-local requirement {key}"
                    )));
                }
            }
            entry.validate().map_err(|reason| {
                ReadError::Invalid(format!(
                    "entry {}: {reason}",
                    entry.id.as_deref().unwrap_or("(without id)")
                ))
            })?;
        }
        Ok(view)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ViewEntry {
    #[serde(
        default,
        deserialize_with = "present_string",
        skip_serializing_if = "Option::is_none"
    )]
    pub id: Option<String>,
    #[serde(
        default,
        deserialize_with = "present_string",
        skip_serializing_if = "Option::is_none"
    )]
    pub created: Option<String>,
    pub anchor: Anchor,
    /// Node paths restricted by an ambiguous disabled-action assignment until its anchor is confirmed.
    #[serde(
        default,
        rename = "disabled-action-candidates",
        skip_serializing_if = "BTreeSet::is_empty"
    )]
    pub disabled_action_candidates: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Members::is_empty")]
    pub properties: Members,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
    pub fields: Fields,
    #[serde(
        default,
        rename = "owned-empty",
        skip_serializing_if = "BTreeSet::is_empty",
        deserialize_with = "read_owned_empty"
    )]
    pub owned_empty: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<Reference>,
}

impl PartialEq for ViewEntry {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.created == other.created
            && self.anchor == other.anchor
            && self.disabled_action_candidates == other.disabled_action_candidates
            && self.properties == other.properties
            && self.requires == other.requires
            && self.fields.iter().eq(other.fields.iter())
            && self.owned_empty == other.owned_empty
            && self.refs == other.refs
    }
}

impl ViewEntry {
    /// Read the stored tag names. Use assignment_for_entry to validate the fields.
    pub fn assigned_tags(&self) -> &[String] {
        match self.fields.get("tags") {
            Some(FieldValue::Texts(tags)) => tags,
            _ => &[],
        }
    }

    fn validate(&self) -> Result<(), &'static str> {
        if self
            .id
            .as_ref()
            .is_some_and(|id| id.len() != 10 || !id.bytes().all(|b| ALPHABET.contains(&b)))
        {
            return Err("invalid id");
        }
        if self
            .created
            .as_ref()
            .is_some_and(|created| !created.ends_with('Z') || created.parse::<Timestamp>().is_err())
        {
            return Err("invalid created timestamp");
        }
        if self.disabled_action_candidates.contains("") {
            return Err("empty node path in disabled-action-candidates");
        }
        if self
            .owned_empty
            .iter()
            .any(|key| self.fields.contains_key(key))
        {
            return Err("a field cannot be both populated and owned-empty");
        }
        self.anchor.validate()?;
        for reference in &self.refs {
            reference.validate()?;
        }
        Ok(())
    }
}

pub(crate) fn read_owned_empty<'de, D: Deserializer<'de>>(
    input: D,
) -> Result<BTreeSet<String>, D::Error> {
    use serde::de::Error;
    let mut keys = BTreeSet::new();
    for key in Vec::<String>::deserialize(input)? {
        let qualified = key.rsplit_once('.').is_some_and(|(owner, name)| {
            !owner.is_empty() && crate::config::valid_property_name(name)
        });
        if !qualified || !keys.insert(key) {
            return Err(D::Error::custom(
                "owned-empty requires distinct qualified property names",
            ));
        }
    }
    if keys.is_empty() {
        return Err(D::Error::custom(
            "omit owned-empty when no property is cleared",
        ));
    }
    Ok(keys)
}

// A missing key can be repaired. A key with an invalid value must be diagnosed and preserved.
fn present_string<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    String::deserialize(deserializer).map(Some)
}

const ALPHABET: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";

/// Allocate and reserve a project-unique ten-character Crockford base32 entry ID.
pub fn fresh_id(used: &mut HashSet<String>) -> String {
    seeded_id(used, fastrand::u64(..))
}

/// Reserve a pseudorandom ID from a repeatable seed when replaying a reviewed repair.
pub fn seeded_id(used: &mut HashSet<String>, seed: u64) -> String {
    let mut random = fastrand::Rng::with_seed(seed);
    loop {
        let id: String = (0..10)
            .map(|_| char::from(ALPHABET[random.usize(..ALPHABET.len())]))
            .collect();
        if used.insert(id.clone()) {
            return id;
        }
    }
}

pub fn creation_time() -> String {
    Timestamp::now().to_string()
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Confirmed,
    Unconfirmed,
    Orphan,
    Deleted,
}

impl Status {
    pub fn is_orphan(self) -> bool {
        matches!(self, Self::Orphan | Self::Deleted)
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    pub path: String,
    pub fingerprint: String,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
}

impl Reference {
    fn same_source(&self, root: &str) -> bool {
        self.path
            .strip_prefix(root)
            .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('#'))
    }

    fn shared_prefix(&self, node: &Node) -> usize {
        node.path
            .bytes()
            .zip(self.path.bytes())
            .take_while(|(a, b)| a == b)
            .count()
    }

    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        if self.path.is_empty() {
            return Err("empty node path");
        }
        let reserved = self.path.starts_with(deleted::PREFIX);
        if reserved != (self.status == Status::Deleted)
            || (reserved && deleted_original_path(&self.path).is_none())
        {
            return Err("a deleted reference needs a valid deleted address and deleted status");
        }
        if !valid_fingerprint(&self.fingerprint) {
            return Err("invalid fingerprint");
        }
        if self.was.is_some() != (self.status == Status::Unconfirmed) {
            return Err("only an unconfirmed link must carry its previous path in was");
        }
        Ok(())
    }
}

fn valid_fingerprint(fingerprint: &str) -> bool {
    fingerprint.len() == 16
        && fingerprint
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    #[serde(flatten)]
    pub link: Reference,
    #[serde(skip_serializing_if = "Option::is_none")]
    quote: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lines: Option<String>,
}

impl Anchor {
    /// Anchor a new view entry to the selected node in the current outline.
    pub fn for_node(node: &Node) -> Self {
        Self {
            link: Reference {
                path: node.path.clone(),
                fingerprint: node.fingerprint.clone(),
                status: Status::Confirmed,
                was: None,
            },
            quote: None,
            lines: None,
        }
    }

    pub fn has_quote(&self) -> bool {
        self.quote.is_some()
    }

    /// Locate the saved text inside the resolved node. Line offsets disambiguate repeated quotes.
    pub fn resolve_quote(&mut self, node: &[u8], previous_path: &str) {
        if self.link.status == Status::Deleted {
            return;
        }
        let Some(quote) = self.quote.as_deref() else {
            return;
        };
        let previous_line = self
            .lines
            .as_deref()
            .and_then(|range| range.split_once(".."))
            .and_then(|(start, _)| start.parse::<usize>().ok())
            .unwrap_or(0);
        let mut line: usize = 0;
        let mut nearest: Option<usize> = None;
        let Some(first) = quote.chars().next() else {
            return;
        };
        for chunk in node.utf8_chunks() {
            let mut text = chunk.valid();
            while let Some(offset) = text.find(quote) {
                line += text.as_bytes()[..offset]
                    .iter()
                    .filter(|&&c| c == b'\n')
                    .count();
                if nearest
                    .is_none_or(|best| line.abs_diff(previous_line) < best.abs_diff(previous_line))
                {
                    nearest = Some(line);
                }
                // Advance one character so overlapping occurrences remain selectable.
                text = &text[offset + first.len_utf8()..];
                line += usize::from(first == '\n');
            }
            line += text.bytes().filter(|&c| c == b'\n').count();
        }
        if let Some(start) = nearest {
            if self.lines.is_some() {
                let end = start + quote.lines().count().max(1);
                self.lines = Some(format!("{start}..{end}"));
            }
        } else {
            self.link.status = Status::Unconfirmed;
            self.link
                .was
                .get_or_insert_with(|| previous_path.to_owned());
            self.lines = None;
        }
    }

    fn validate(&self) -> Result<(), &'static str> {
        self.link.validate()?;
        if let Some(lines) = &self.lines {
            if self.quote.is_none() {
                return Err("anchor lines require a quote");
            }
            let valid_range = lines
                .split_once("..")
                .and_then(|(a, b)| Some(a.parse::<usize>().ok()? <= b.parse::<usize>().ok()?));
            if valid_range != Some(true) {
                return Err("invalid anchor lines");
            }
        }
        Ok(())
    }

    /// Look up a single anchor without allocating an index. For a view use [`AnchorIndex::display_target`].
    pub fn target(&self, outline: &Outline) -> Option<usize> {
        let link = &self.link;
        if link.status.is_orphan() || !link.same_source(&outline.nodes.first()?.path) {
            return None;
        }
        let nodes = &outline.nodes;
        nodes
            .iter()
            .position(|node| node.path == link.path)
            .or_else(|| {
                nodes
                    .iter()
                    .enumerate()
                    .rev()
                    .filter(|(_, node)| node.fingerprint == link.fingerprint)
                    .max_by_key(|(_, node)| link.shared_prefix(node))
                    .map(|(index, _)| index)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str =
        include_str!("../../../examples/.ardent/views/notes.md/markdown-task.yaml");

    fn outline(children: &[(&str, &str)]) -> Outline {
        let root = ("notes.md", "0123456789abcdef");
        let nodes = std::iter::once(&root)
            .chain(children)
            .map(|(path, fingerprint)| Node {
                path: (*path).into(),
                label: String::new(),
                kind: String::new(),
                named_sibling: None,
                type_tag: "test.test".into(),
                range: 0..0,
                fingerprint: (*fingerprint).into(),
            })
            .collect();
        Outline { nodes }
    }

    #[test]
    fn indexed_display_stays_in_the_source_and_breaks_fingerprint_ties_in_outline_order()
    -> Result<(), ReadError> {
        let mut anchor = ViewFile::from_yaml(FIXTURE)?.entries.remove(0).anchor;
        let print = anchor.link.fingerprint.as_str();
        let local = outline(&[
            ("notes.md#other", print),
            ("notes.md#list.1/item.3", print),
            ("notes.md#list.1/item.4", print),
        ]);
        let mut other = outline(&[("other.md#list.1/item.2", print)]);
        other.nodes[0].path = "other.md".into();
        let index = AnchorIndex::new([("notes.md", &local), ("other.md", &other)]);
        assert_eq!(anchor.target(&local), Some(2));
        assert_eq!(index.display_target("notes.md", &anchor), Some(2));
        assert_eq!(index.display_target("other.md", &anchor), None);
        anchor.link.status = Status::Orphan;
        assert_eq!(index.display_target("notes.md", &anchor), None);
        Ok(())
    }

    #[test]
    fn surviving_path_wins_and_missing_path_falls_back_to_its_fingerprint() -> Result<(), ReadError>
    {
        let entry = &ViewFile::from_yaml(FIXTURE)?.entries[0];
        let print = "9b9ce72d777f1219";
        let renumbered = ("notes.md#list.1/item.1", print);
        let original = ("notes.md#list.1/item.2", print);
        assert_eq!(entry.anchor.target(&outline(&[original])), Some(1));
        let reused = (original.0, "0123456789abcdef");
        assert_eq!(
            entry.anchor.target(&outline(&[renumbered, reused])),
            Some(2)
        );
        assert_eq!(entry.anchor.target(&outline(&[renumbered])), Some(1));
        assert_eq!(entry.anchor.target(&outline(&[])), None);
        let orphan = ViewFile::from_yaml(&FIXTURE.replace("confirmed", "orphan"))?;
        assert_eq!(orphan.entries[0].anchor.target(&outline(&[original])), None);
        Ok(())
    }

    #[test]
    fn fields_preserve_order_and_yaml_types() -> Result<(), ReadError> {
        let input = FIXTURE.replace(
            "deadline: \"2026-12-01\"",
            "z: \"false\"\n      a: 2.5\n      done: false\n      tags: [one, two]",
        );
        let view = ViewFile::from_yaml(&input)?;
        let fields = &view.entries[0].fields;
        assert_eq!(
            fields.keys().collect::<Vec<_>>(),
            ["z", "a", "done", "tags"]
        );
        assert_eq!(fields["z"], FieldValue::Text("false".into()));
        assert_eq!(fields["a"], FieldValue::Number(2.5));
        assert_eq!(fields["done"], FieldValue::Flag(false));
        assert_eq!(
            fields["tags"],
            FieldValue::Texts(vec!["one".into(), "two".into()])
        );
        Ok(())
    }

    #[test]
    fn missing_metadata_is_repairable_without_coercing_plugin_fields()
    -> Result<(), Box<dyn std::error::Error>> {
        let input = FIXTURE
            .replace("- id: 4k2m9qx7tb\n    created: 2026-11-29T08:00:00Z\n    anchor:", "- anchor:")
            .replace("deadline: \"2026-12-01\"", "deadline: \"false\"\n      serial: 18446744073709551615\n      quoted: \"00100\"\n      tags: [one, '02']");
        let mut file = ViewFile::from_yaml(&input)?;
        let entry = &mut file.entries[0];
        assert_eq!(entry.id, None);
        assert_eq!(entry.created, None);
        let mut used = HashSet::new();
        let id = fresh_id(&mut used);
        assert!(used.contains(&id));
        entry.id = Some(id);
        entry.created = Some(creation_time());
        assert_eq!(entry.fields["serial"], FieldValue::Unsigned(u64::MAX));
        assert_eq!(entry.fields["deadline"], FieldValue::Text("false".into()));
        assert_eq!(entry.fields["quoted"], FieldValue::Text("00100".into()));
        let encoded = yaml::to_string(&file)?;
        assert!(!encoded.contains("refs:"));
        assert_eq!(ViewFile::from_yaml(&encoded)?, file);
        Ok(())
    }

    #[test]
    fn insert_preserves_existing_order() -> Result<(), ReadError> {
        let mut file = ViewFile::from_yaml(FIXTURE)?;
        let mut first = file.entries[0].clone();
        first.id = Some("3333333333".into());
        file.entries.push(first.clone());
        first.id = Some("2222222222".into());
        file.insert_by_id(first);
        assert_eq!(
            file.entries
                .iter()
                .filter_map(|e| e.id.as_deref())
                .collect::<Vec<_>>(),
            ["2222222222", "4k2m9qx7tb", "3333333333"]
        );
        Ok(())
    }

    #[test]
    fn sync_refreshes_a_surviving_paths_fingerprint_and_retries_orphans() -> Result<(), ReadError> {
        let entry = &mut ViewFile::from_yaml(FIXTURE)?.entries[0];
        let changed = "aaaa1111bbbb2222";
        let original = entry.anchor.link.path.clone();
        let initial = outline(&[(&original, changed)]);
        assert_eq!(
            AnchorIndex::new([("notes.md", &initial)]).resolve(&mut entry.anchor.link),
            Some("notes.md")
        );
        assert_eq!(entry.anchor.link.fingerprint, changed);
        assert_eq!(AnchorIndex::new([]).resolve(&mut entry.anchor.link), None);
        assert_eq!(entry.anchor.link.status, Status::Orphan);
        let renamed = "plan.md#list.1/item.2";
        let target = Outline {
            nodes: vec![
                Node {
                    path: "plan.md".into(),
                    ..initial.nodes[0].clone()
                },
                Node {
                    path: renamed.into(),
                    ..initial.nodes[1].clone()
                },
            ],
        };
        assert_eq!(
            AnchorIndex::new([("plan.md", &target)]).resolve(&mut entry.anchor.link),
            Some("plan.md")
        );
        assert_eq!(entry.anchor.link.path, renamed);
        assert_eq!(entry.anchor.link.status, Status::Confirmed);
        Ok(())
    }

    #[test]
    fn ambiguous_rebind_preserves_was_until_user_confirmation() -> Result<(), ReadError> {
        let entry = &mut ViewFile::from_yaml(FIXTURE)?.entries[0];
        let old = entry.anchor.link.path.clone();
        let print = entry.anchor.link.fingerprint.as_str();
        let other = Outline {
            nodes: vec![
                Node {
                    path: "a.md".into(),
                    ..outline(&[]).nodes[0].clone()
                },
                Node {
                    path: "a.md#item".into(),
                    ..outline(&[("", print)]).nodes[1].clone()
                },
            ],
        };
        let local = outline(&[("notes.md#list.1/item.1", print)]);
        let index = AnchorIndex::new([("a.md", &other), ("notes.md", &local)]);
        assert_eq!(index.resolve(&mut entry.anchor.link), Some("notes.md"));
        assert_eq!(entry.anchor.link.status, Status::Unconfirmed);
        assert_eq!(entry.anchor.link.was.as_deref(), Some(old.as_str()));
        index.resolve(&mut entry.anchor.link);
        assert_eq!(entry.anchor.link.status, Status::Unconfirmed);
        assert_eq!(entry.anchor.link.was.as_deref(), Some(old.as_str()));
        Ok(())
    }

    #[test]
    fn a_partial_scan_refreshes_exact_links_and_leaves_the_rest_intact() -> Result<(), ReadError> {
        let entry = &mut ViewFile::from_yaml(FIXTURE)?.entries[0];
        let old = entry.anchor.link.clone();
        let print = old.fingerprint.as_str();
        let partial = outline(&[("notes.md#new", print)]);
        let index = AnchorIndex::new([("notes.md", &partial)]);
        assert_eq!(index.resolve_exact(&mut entry.anchor.link), None);
        assert_eq!(entry.anchor.link, old);
        entry.refs.push(old.clone());
        entry
            .fields
            .insert("text".into(), FieldValue::Text(format!("@[{}]", old.path)));
        let original = entry.clone();
        index.resolve_exact_refs(entry, None);
        assert_eq!(entry, &original);

        let fingerprint = "1234567812345678";
        let exact = outline(&[(&old.path, fingerprint)]);
        let index = AnchorIndex::new([("notes.md", &exact)]);
        index.resolve_exact_refs(entry, None);
        assert_eq!(entry.refs[0].fingerprint, fingerprint);
        assert_eq!(
            index.resolve_exact(&mut entry.anchor.link),
            Some("notes.md")
        );
        assert_eq!(entry.anchor.link.fingerprint, fingerprint);
        Ok(())
    }

    #[test]
    fn reorder_rewrites_original_links_once_including_synthetic_descendants()
    -> Result<(), ReadError> {
        use std::collections::BTreeMap;
        let entry = &mut ViewFile::from_yaml(FIXTURE)?.entries[0];
        let first = r"m.md#A\/B.1";
        let last = r"m.md#A\/B.2";
        let first_child = format!("{first}/child");
        let last_child = format!("{last}/child");
        entry.anchor.link.path.clone_from(&first_child);
        entry.anchor.link.status = Status::Unconfirmed;
        entry.anchor.link.was = Some("m.md#old".into());
        entry.refs = vec![entry.anchor.link.clone()];
        entry.disabled_action_candidates.insert(last_child.clone());
        entry.fields.insert(
            "links".into(),
            FieldValue::Texts(vec![
                format!("see @[{first_child}] and @[{last_child}]"),
                format!("@[{first}]"),
            ]),
        );
        let paths = BTreeMap::from([(first.into(), last.into()), (last.into(), first.into())]);
        assert!(entry.remap_node_paths(&paths, None, None));
        assert_eq!(entry.anchor.link.path, last_child);
        assert_eq!(entry.refs[0], entry.anchor.link);
        assert_eq!(entry.refs[0].was.as_deref(), Some("m.md#old"));
        assert_eq!(entry.refs[0].status, Status::Unconfirmed);
        assert!(entry.disabled_action_candidates.contains(&first_child));
        assert_eq!(
            entry.fields["links"],
            FieldValue::Texts(vec![
                format!("see @[{last_child}] and @[{first_child}]"),
                format!("@[{last}]"),
            ])
        );
        Ok(())
    }

    #[test]
    fn deleted_references_survive_a_reused_path_and_fingerprint()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::collections::BTreeMap;

        let mut file = ViewFile::from_yaml(FIXTURE)?;
        let entry = &mut file.entries[0];
        let first = entry.anchor.link.path.clone();
        let fingerprint = entry.anchor.link.fingerprint.clone();
        let child = format!(r"{first}/part\]one");
        let survivor = "notes.md#list.1/item.3";
        entry.anchor.link.status = Status::Unconfirmed;
        entry.anchor.link.was = Some("notes.md#earlier".into());
        entry.disabled_action_candidates.insert(survivor.into());
        entry.refs.push(entry.anchor.link.clone());
        entry.fields.insert(
            "links".into(),
            FieldValue::Texts(vec![
                format!("@[{child}]"),
                format!("@[{first}]"),
                format!("@[{survivor}]"),
            ]),
        );
        let deleted = DeletedSubtree {
            root: first.clone(),
            id: "0123456789abcdef0123456789abcdef".into(),
            fingerprints: BTreeMap::from([
                (first.clone(), fingerprint.clone()),
                (child.clone(), fingerprint.clone()),
            ]),
        };
        let mapped = BTreeMap::from([(survivor.into(), first.clone())]);
        assert!(file.remap_after_deletion(&mapped, Some(&deleted), None));
        let entry = &mut file.entries[0];
        let anchor = entry.anchor.link.clone();
        let captured = deleted.reference(&child).ok_or("missing child")?;
        assert_eq!(entry.refs, [captured.clone(), anchor.clone()]);
        assert_eq!(anchor.fingerprint, fingerprint);
        assert_eq!(anchor.status, Status::Deleted);
        assert_eq!(anchor.was, None);
        assert_eq!(deleted_original_path(&anchor.path), Some(first.as_str()));
        assert!(entry.disabled_action_candidates.is_empty());
        assert_eq!(
            entry.fields["links"],
            FieldValue::Texts(vec![
                format!("@[{}]", captured.path),
                format!("@[{}]", anchor.path),
                format!("@[{first}]")
            ])
        );
        assert_eq!(
            Reference::path_in_text(&format!("@[{}]", captured.path)),
            Some(captured.path.as_str())
        );
        let current = outline(&[(&first, &fingerprint)]);
        let index = AnchorIndex::new([("notes.md", &current)]);
        assert_eq!(entry.anchor.target(&current), None);
        assert_eq!(index.resolve_exact(&mut entry.anchor.link), None);
        assert_eq!(index.resolve(&mut entry.anchor.link), None);
        index.resolve_exact_refs(entry, None);
        index.resolve_refs(entry, None);
        index.update_refs_after_edit(entry, None);
        assert_eq!(entry.anchor.link, anchor);
        assert_eq!(entry.refs[0], captured);
        assert_eq!(entry.refs[1], anchor);
        assert_eq!(
            entry.refs[2],
            index.reference(&first).ok_or("missing survivor")?
        );
        assert_eq!(ViewFile::from_yaml(&yaml::to_string(&file)?)?, file);
        Ok(())
    }

    #[test]
    fn text_references_follow_their_nodes_and_deduplicate_in_field_order() -> Result<(), ReadError>
    {
        let entry = &mut ViewFile::from_yaml(FIXTURE)?.entries[0];
        let target = r"notes.md#quoted\]name";
        let old = "notes.md#old";
        let print = "aaaa1111bbbb2222";
        let outline = outline(&[(target, print), ("notes.md#B", "bbbb2222cccc3333")]);
        entry.refs.push(Reference {
            path: old.into(),
            fingerprint: print.into(),
            status: Status::Confirmed,
            was: None,
        });
        entry.fields.insert(
            "links".into(),
            FieldValue::Texts(vec![
                format!("first @[{old}]"),
                format!("then @[notes.md#B] and @[{target}]"),
            ]),
        );
        let index = AnchorIndex::new([("notes.md", &outline)]);
        index.resolve_refs(entry, None);
        assert_eq!(
            entry
                .refs
                .iter()
                .map(|r| r.path.as_str())
                .collect::<Vec<_>>(),
            [target, "notes.md#B"]
        );
        assert_eq!(
            entry.fields["links"],
            FieldValue::Texts(vec![
                format!("first @[{target}]"),
                format!("then @[notes.md#B] and @[{target}]")
            ])
        );
        let first = entry.clone();
        index.resolve_refs(entry, None);
        assert_eq!(entry, &first);
        Ok(())
    }

    #[test]
    fn local_reference_choices_follow_their_targets_even_before_the_field_is_set()
    -> Result<(), ReadError> {
        use crate::tags::{DeclarationValue, MemberDefinition, ValueType};
        use std::collections::BTreeMap;

        let entry = &mut ViewFile::from_yaml(FIXTURE)?.entries[0];
        let old = "notes.md#first.1";
        let renamed = "notes.md#renamed";
        let other = "notes.md#second.1";
        let moved = "notes.md#second.2";
        let choices = |paths: &[&str]| {
            MemberDefinition::draft(
                ValueType::Reference,
                Some(
                    paths
                        .iter()
                        .map(|p| DeclarationValue::Text(format!("@[{p}]")))
                        .collect(),
                ),
            )
        };
        entry
            .properties
            .insert("next".into(), choices(&[old, other]));
        let mut visited = Vec::new();
        entry.visit_node_paths(None, |p| visited.push(p.to_owned()));
        assert!(visited.ends_with(&[old.to_owned(), other.to_owned()]));

        let defaults = |first: &str, second: &str| {
            let mut member = MemberDefinition::draft(ValueType::ReferenceList, Some(vec![]));
            if let MemberDefinition::Detailed { default, .. } = &mut member {
                *default = Some(DeclarationValue::List(vec![
                    DeclarationValue::Text(format!("@[{first}]")),
                    DeclarationValue::Text(format!("@[{second}]")),
                ]));
            }
            member
        };
        entry
            .properties
            .insert("peers".into(), defaults(old, other));
        assert!(entry.properties["peers"].explicit_default().is_some());
        let before = outline(&[(old, "0000000000000001"), (other, "0000000000000002")]);
        AnchorIndex::new([("notes.md", &before)]).update_refs_after_edit(entry, None);
        assert!(entry.refs.iter().any(|r| r.path == old));
        assert!(entry.refs.iter().any(|r| r.path == other));
        let after = outline(&[(renamed, "0000000000000001"), (other, "0000000000000002")]);
        AnchorIndex::new([("notes.md", &after)]).resolve_refs(entry, None);
        assert_eq!(entry.properties["next"], choices(&[renamed, other]));
        assert!(!entry.fields.contains_key("self.next"));

        entry
            .fields
            .insert("self.next".into(), FieldValue::Text(format!("@[{other}]")));
        assert!(entry.remap_node_paths(
            &BTreeMap::from([(other.into(), moved.into())]),
            None,
            None
        ));
        assert_eq!(entry.properties["next"], choices(&[renamed, moved]));
        assert_eq!(entry.properties["peers"], defaults(renamed, moved));
        assert_eq!(
            entry.fields["self.next"],
            FieldValue::Text(format!("@[{moved}]"))
        );
        assert!(entry.refs.iter().any(|r| r.path == moved));
        Ok(())
    }

    #[test]
    fn editing_a_field_keeps_the_metadata_of_surviving_references() -> Result<(), ReadError> {
        let entry = &mut ViewFile::from_yaml(FIXTURE)?.entries[0];
        let outline = outline(&[
            ("notes.md#New", "0000000000000001"),
            ("notes.md#Old", "0000000000000002"),
        ]);
        let index = AnchorIndex::new([("notes.md", &outline)]);
        let old = Reference {
            path: "notes.md#Old".into(),
            fingerprint: "1111111111111111".into(),
            status: Status::Unconfirmed,
            was: Some("notes.md#Earlier".into()),
        };
        let mut removed = old.clone();
        removed.path = "notes.md#Removed".into();
        entry.refs = vec![removed, old.clone()];
        entry.fields.insert(
            "deadline".into(),
            FieldValue::Text("@[notes.md#New]".into()),
        );
        entry
            .fields
            .insert("note".into(), FieldValue::Text("@[notes.md#Old]".into()));
        index.update_refs_after_edit(entry, None);
        assert_eq!(entry.refs.len(), 2);
        assert_eq!(entry.refs[0].path, "notes.md#New");
        assert_eq!(entry.refs[0].status, Status::Confirmed);
        assert_eq!(entry.refs[1], old);
        Ok(())
    }

    #[test]
    fn rejects_invalid_schema_fields_and_anchor_metadata() {
        for (from, to) in [
            ("schema: 1", "schema: 3"),
            ("id: 4k2m9qx7tb", "id: null"),
            ("created: 2026-11-29T08:00:00Z", "created: null"),
            ("created: 2026-11-29T08:00:00Z", "created: yesterday"),
            ("status: confirmed", "status: confirmed\n      bogus: 1"),
            ("status: confirmed", "status: confirmed\n      lines: 0..2"),
            ("status: confirmed", "status: unconfirmed"),
            ("deadline: \"2026-12-01\"", "deadline: {month: 12}"),
        ] {
            assert!(
                ViewFile::from_yaml(&FIXTURE.replace(from, to)).is_err(),
                "{to}"
            );
        }
    }
}
