//! Project tag declarations and the authored values of an individual node.

use std::collections::{BTreeMap, BTreeSet};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::config::valid_property_name;
use crate::theme::Rgb;
use crate::view::{FieldValue, Fields};

mod builtins;
mod definition;
pub use definition::{MemberDefinition, Members, PropertyDefinition};

#[cfg(test)]
mod tests;

pub const TAG_VIEW: &str = "@tags";
const ROOT: &str = "root";
const TAG: &str = "tag";
const PROPERTY: &str = "property";
const DESCRIPTION: MemberDefinition = MemberDefinition::Type(ValueType::String);

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(transparent)]
pub struct TagDefinitions {
    custom: BTreeMap<String, CustomTag>,
    #[serde(skip)]
    formats: BTreeMap<String, FormatTag>,
    #[serde(skip)]
    deferred_bases: BTreeSet<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FormatTag {
    pub base: Vec<String>,
    pub properties: Members,
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
struct CustomTag {
    base: Vec<String>,
    color: Rgb,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    properties: Members,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ValueType {
    String,
    Boolean,
    Integer,
    Number,
    #[serde(skip)]
    TypeReference,
}

impl ValueType {
    fn display(self, value: &FieldValue) -> Option<String> {
        match (self, value) {
            (Self::TypeReference, FieldValue::Text(v)) => self.parse(v).map(|_| v.clone()),
            (Self::String, FieldValue::Text(v)) => Some(v.clone()),
            (Self::Boolean, FieldValue::Flag(v)) => Some(v.to_string()),
            (Self::Integer | Self::Number, FieldValue::Integer(v)) => Some(v.to_string()),
            (Self::Integer | Self::Number, FieldValue::Unsigned(v)) => Some(v.to_string()),
            (Self::Number, FieldValue::Number(v)) if v.is_finite() => Some(v.to_string()),
            _ => None,
        }
    }

    fn parse(self, draft: &str) -> Option<FieldValue> {
        match self {
            Self::String => Some(FieldValue::Text(draft.to_owned())),
            Self::Boolean => draft.parse().ok().map(FieldValue::Flag),
            Self::Integer => draft
                .parse()
                .ok()
                .map(FieldValue::Integer)
                .or_else(|| draft.parse().ok().map(FieldValue::Unsigned)),
            Self::Number => Self::Integer.parse(draft).or_else(|| {
                draft
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .map(FieldValue::Number)
            }),
            Self::TypeReference => [
                "String",
                "Boolean",
                "Integer",
                "Number",
                "ValueType",
                "Tag",
                "List<Tag>",
                "Color",
                "Dyn",
            ]
            .iter()
            .any(|name| name.eq_ignore_ascii_case(draft))
            .then(|| FieldValue::Text(draft.to_owned())),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagProperty {
    pub kind: ValueType,
    pub inline: bool,
    pub key: String,
    pub label: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagAssignment {
    pub tags: Vec<(String, Rgb)>,
    pub properties: Vec<TagProperty>,
    /// Includes inherited declarations whose values have not been set on this node.
    pub member_keys: Vec<String>,
}

#[derive(Debug)]
pub enum AssignmentError {
    Invalid(String),
    UnavailableBase(String),
}

impl std::fmt::Display for AssignmentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(reason) => f.write_str(reason),
            Self::UnavailableBase(base) => {
                write!(f, "format tag base {base:?} is unavailable")
            }
        }
    }
}

impl std::error::Error for AssignmentError {}

impl TagDefinitions {
    pub fn is_empty(&self) -> bool {
        self.custom.is_empty()
    }

    /// Qualified bases that the enabled format plugins must supply.
    pub fn format_bases(&self) -> BTreeSet<&str> {
        self.custom
            .values()
            .flat_map(|tag| &tag.base)
            .map(String::as_str)
            .filter(|&id| builtins::tag(id).is_none() && !self.custom.contains_key(id))
            .collect()
    }

    /// Attach declarations checked by the format host after project configuration has loaded.
    pub fn resolve_formats(
        &mut self,
        formats: BTreeMap<String, FormatTag>,
        deferred_bases: BTreeSet<String>,
    ) -> Result<(), String> {
        if let Some(base) = self
            .format_bases()
            .into_iter()
            .find(|id| !formats.contains_key(*id) && !deferred_bases.contains(*id))
        {
            return Err(format!("unknown format tag base {base:?}"));
        }
        self.formats = formats;
        self.deferred_bases = deferred_bases;
        Ok(())
    }

    pub fn is_format_member(&self, type_tag: &str, key: &str) -> bool {
        if matches!(key, "root.type" | "root.tags") {
            return true;
        }
        let Some((owner, name)) = key.rsplit_once('.') else {
            return false;
        };
        if !self
            .formats
            .get(owner)
            .is_some_and(|tag| tag.properties.contains_key(name))
        {
            return false;
        }
        let mut pending = vec![type_tag];
        let mut seen = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if id == owner {
                return true;
            }
            if seen.insert(id)
                && let Some(tag) = self.formats.get(id)
            {
                pending.extend(tag.base.iter().map(String::as_str));
            }
        }
        false
    }

    fn declaration(&self, id: &str) -> Option<(&[String], &Members)> {
        if let Some(tag) = self.custom.get(id) {
            return Some((&tag.base, &tag.properties));
        }
        self.formats
            .get(id)
            .map(|tag| (tag.base.as_slice(), &tag.properties))
    }

    pub fn tag_bases(&self, id: &str) -> Option<Vec<&str>> {
        if let Some((bases, _)) = builtins::tag(id) {
            return Some(bases.to_vec());
        }
        self.declaration(id)
            .map(|(bases, _)| bases.iter().map(String::as_str).collect())
    }

    pub fn tag_description(&self, id: &str) -> Option<&str> {
        if let Some((_, description)) = builtins::tag(id) {
            return Some(description);
        }
        self.custom
            .get(id)
            .and_then(|tag| tag.description.as_deref())
            .or_else(|| self.formats.get(id)?.description.as_deref())
    }

    pub fn property_definition(&self, key: &str) -> Option<PropertyDefinition> {
        if let Some(property) = builtins::property(key) {
            return Some(property);
        }
        let (owner, name) = key.rsplit_once('.')?;
        Some(self.declaration(owner)?.1.get(name)?.property_definition())
    }

    pub(crate) fn validate<'a>(
        &self,
        formats: impl Iterator<Item = &'a String>,
    ) -> Result<(), String> {
        let formats: BTreeSet<_> = formats.map(String::as_str).collect();
        let mut children = BTreeMap::<&str, Vec<&str>>::new();
        children.insert(ROOT, vec![TAG, PROPERTY]);
        let mut remaining = BTreeMap::from([(TAG, 1), (PROPERTY, 1)]);
        let mut ready = BTreeSet::from([ROOT]);
        for (id, tag) in &self.custom {
            if builtins::tag(id).is_some()
                || !id.split('.').all(valid_property_name)
                || id
                    .split_once('.')
                    .is_some_and(|(ns, _)| formats.contains(ns))
            {
                return Err(format!("invalid or reserved tag {id:?}"));
            }
            if let Some(name) = tag
                .properties
                .keys()
                .find(|name| !valid_property_name(name))
            {
                return Err(format!("{id}: invalid property name {name:?}"));
            }
            if tag.base.is_empty() {
                return Err(format!("{id}: custom tags must inherit from #tag"));
            }
            for base in &tag.base {
                if builtins::tag(base).is_none() && !self.custom.contains_key(base) {
                    if !base.split_once('.').is_some_and(|(ns, local)| {
                        formats.contains(ns)
                            && !local.is_empty()
                            && local
                                .bytes()
                                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
                    }) {
                        return Err(format!("{id}: unknown base {base:?}"));
                    }
                    ready.insert(base);
                }
                children.entry(base).or_default().push(id);
            }
            remaining.insert(id.as_str(), tag.base.len());
        }
        // Process a tag after every base, without recursing on user input.
        let mut custom = BTreeSet::from([TAG]);
        while let Some(base) = ready.pop_first() {
            for id in children.get(base).into_iter().flatten().copied() {
                if custom.contains(base) {
                    custom.insert(id);
                }
                if let Some(count) = remaining.get_mut(id) {
                    *count -= 1;
                    if *count == 0 {
                        if id != PROPERTY && !custom.contains(id) {
                            return Err(format!("{id}: custom tags must inherit from #tag"));
                        }
                        ready.insert(id);
                    }
                }
            }
        }
        if let Some((id, _)) = remaining.into_iter().find(|(_, count)| *count != 0) {
            return Err(format!("cyclic tag hierarchy involving {id}"));
        }
        Ok(())
    }

    fn node_members<'a>(
        &'a self,
        ids: &[String],
    ) -> Result<IndexMap<String, &'a MemberDefinition>, AssignmentError> {
        let mut members = IndexMap::from([("root.description".to_string(), &DESCRIPTION)]);
        let mut pending: Vec<_> = ids.iter().rev().map(|id| (id.as_str(), false)).collect();
        let mut seen = BTreeSet::new();
        while let Some((id, bases_visited)) = pending.pop() {
            if builtins::tag(id).is_some() {
                if seen.insert(id) {
                    for (key, declaration) in builtins::node_members(id) {
                        members.insert((*key).into(), declaration);
                    }
                }
                continue;
            }
            if self.deferred_bases.contains(id) {
                return Err(AssignmentError::UnavailableBase(id.into()));
            }
            let (bases, properties) = self
                .declaration(id)
                .ok_or_else(|| AssignmentError::Invalid(format!("unresolved tag base {id:?}")))?;
            if bases_visited {
                members.extend(
                    properties
                        .iter()
                        .map(|(name, member)| (format!("{id}.{name}"), member)),
                );
            } else if seen.insert(id) {
                pending.push((id, true));
                pending.extend(bases.iter().rev().map(|base| (base.as_str(), false)));
            }
        }
        Ok(members)
    }

    /// Resolve an assignment in display order. Member keys retain the declaring tag through every base.
    pub fn assignment(&self, fields: &Fields) -> Result<TagAssignment, AssignmentError> {
        let ids = match fields.get("tags") {
            Some(FieldValue::Texts(ids)) => ids.as_slice(),
            None => &[],
            _ => {
                return Err(AssignmentError::Invalid(
                    "tags must be a list of custom tag IDs".into(),
                ));
            }
        };
        let mut assignment = TagAssignment::default();
        let mut applied = BTreeSet::new();
        for id in ids {
            let tag = self
                .custom
                .get(id)
                .ok_or_else(|| AssignmentError::Invalid(format!("unknown custom tag {id:?}")))?;
            if applied.insert(id.as_str()) {
                assignment.tags.push((id.clone(), tag.color));
            }
        }
        let declarations = self.node_members(ids)?;
        if let Some(key) = fields
            .keys()
            .find(|key| key.as_str() != "tags" && !declarations.contains_key(*key))
        {
            return Err(AssignmentError::Invalid(format!(
                "undeclared or read-only property {key:?}"
            )));
        }
        let mut label_keys: Vec<_> = declarations.keys().cloned().collect();
        label_keys.extend(["root.type".to_string(), "root.tags".to_string()]);
        let labels = distinct_labels(&label_keys);
        for (key, declaration) in &declarations {
            let Some(value) = fields.get(key) else {
                continue;
            };
            let (ty, inline) = declaration.settings();
            let value = ty
                .display(value)
                .ok_or_else(|| AssignmentError::Invalid(format!("{key}: expected {ty:?}")))?;
            assignment.properties.push(TagProperty {
                kind: ty,
                inline,
                key: key.clone(),
                label: labels[key.as_str()].to_owned(),
                value,
            });
        }
        assignment.member_keys = declarations.into_keys().collect();
        Ok(assignment)
    }

    /// Validate a replacement against the current assignment and its declaration.
    pub fn parse_edit(
        &self,
        fields: &Fields,
        key: &str,
        draft: &str,
    ) -> Result<FieldValue, String> {
        let assignment = self.assignment(fields).map_err(|error| error.to_string())?;
        let ty = assignment
            .properties
            .iter()
            .find(|property| property.key == key)
            .ok_or_else(|| format!("no writable property {key:?}"))?
            .kind;
        ty.parse(draft)
            .ok_or_else(|| format!("{key}: expected {ty:?}"))
    }
}

/// Shortest distinguishing suffixes among the supplied declaration keys.
pub fn distinct_labels(keys: &[String]) -> BTreeMap<&str, &str> {
    label_suffixes(keys.iter().map(|key| {
        let local = key.rsplit('.').next().unwrap_or(key);
        (key.as_str(), local)
    }))
}

/// A legacy provider's local name may itself contain dots. Keep it intact when shortening its path.
pub fn label_suffixes<'a>(
    paths: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> BTreeMap<&'a str, &'a str> {
    let paths: Vec<_> = paths.into_iter().collect();
    let suffixes = |path: &'a str, local: &str| {
        path.strip_suffix(local)
            .unwrap_or("")
            .rmatch_indices('.')
            .map(move |(dot, _)| &path[dot + 1..])
            .chain(std::iter::once(path))
    };
    let mut counts = BTreeMap::<&str, usize>::new();
    for &(path, local) in &paths {
        for suffix in suffixes(path, local) {
            *counts.entry(suffix).or_default() += 1;
        }
    }
    paths
        .into_iter()
        .map(|(path, local)| {
            let label = suffixes(path, local)
                .find(|suffix| counts[suffix] == 1)
                .unwrap_or(path);
            (path, label)
        })
        .collect()
}
