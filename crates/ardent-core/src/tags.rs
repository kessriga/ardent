//! Project tag declarations and the authored values of an individual node.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::config::valid_property_name;
use crate::theme::Rgb;
use crate::view::{FieldValue, Fields};

#[cfg(test)]
mod tests;

pub const TAG_VIEW: &str = "@tags";
const ROOT: &str = "root";
const TAG: &str = "tag";

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(transparent)]
pub struct TagDefinitions {
    custom: BTreeMap<String, CustomTag>,
    #[serde(skip)]
    formats: BTreeMap<String, FormatTag>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FormatTag {
    pub base: Vec<String>,
    pub properties: BTreeMap<String, MemberDefinition>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
struct CustomTag {
    base: Vec<String>,
    color: Rgb,
    #[serde(default)]
    properties: BTreeMap<String, MemberDefinition>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ValueType {
    String,
    Boolean,
    Integer,
    Number,
}

/// A short type name keeps a member in the property modal. An expanded declaration also controls its inline row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum MemberDefinition {
    Type(ValueType),
    Detailed {
        #[serde(rename = "type")]
        kind: ValueType,
        #[serde(default)]
        inline: bool,
    },
}

impl MemberDefinition {
    fn settings(self) -> (ValueType, bool) {
        match self {
            Self::Type(kind) => (kind, false),
            Self::Detailed { kind, inline } => (kind, inline),
        }
    }
}

impl ValueType {
    fn display(self, value: &FieldValue) -> Option<String> {
        match (self, value) {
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
            Self::Number => draft
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .map(FieldValue::Number),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagProperty {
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
            .filter(|&id| id != ROOT && id != TAG && !self.custom.contains_key(id))
            .collect()
    }

    /// Attach declarations checked by the format host after project configuration has loaded.
    pub fn resolve_formats(&mut self, formats: BTreeMap<String, FormatTag>) -> Result<(), String> {
        if let Some(base) = self
            .format_bases()
            .into_iter()
            .find(|id| !formats.contains_key(*id))
        {
            return Err(format!("unknown format tag base {base:?}"));
        }
        self.formats = formats;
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

    fn declaration(&self, id: &str) -> Option<(&[String], &BTreeMap<String, MemberDefinition>)> {
        if let Some(tag) = self.custom.get(id) {
            return Some((&tag.base, &tag.properties));
        }
        self.formats
            .get(id)
            .map(|tag| (tag.base.as_slice(), &tag.properties))
    }

    pub(crate) fn validate<'a>(
        &self,
        formats: impl Iterator<Item = &'a String>,
    ) -> Result<(), String> {
        let formats: BTreeSet<_> = formats.map(String::as_str).collect();
        let mut children = BTreeMap::<&str, Vec<&str>>::new();
        children.insert(ROOT, vec![TAG]);
        let mut remaining = BTreeMap::from([(TAG, 1)]);
        let mut ready = BTreeSet::from([ROOT]);
        for (id, tag) in &self.custom {
            if matches!(id.as_str(), ROOT | TAG)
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
                if base != ROOT && base != TAG && !self.custom.contains_key(base) {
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
                        if !custom.contains(id) {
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

    /// Resolve an assignment in display order. Member keys retain the declaring tag through every base.
    pub fn assignment(&self, fields: &Fields) -> Result<TagAssignment, String> {
        let ids = match fields.get("tags") {
            Some(FieldValue::Texts(ids)) => ids.as_slice(),
            None => &[],
            _ => return Err("tags must be a list of custom tag IDs".into()),
        };
        let mut assignment = TagAssignment::default();
        let mut applied = BTreeSet::new();
        for id in ids {
            let tag = self
                .custom
                .get(id)
                .ok_or_else(|| format!("unknown custom tag {id:?}"))?;
            if applied.insert(id.as_str()) {
                assignment.tags.push((id.clone(), tag.color));
            }
        }
        let mut pending: Vec<_> = applied.into_iter().collect();
        let mut seen = BTreeSet::new();
        let mut declarations = BTreeMap::new();
        while let Some(id) = pending.pop() {
            if !seen.insert(id) {
                continue;
            }
            if matches!(id, ROOT | TAG) {
                continue;
            }
            let (bases, properties) = self
                .declaration(id)
                .ok_or_else(|| format!("unresolved tag base {id:?}"))?;
            for (name, ty) in properties {
                declarations.insert((id, name.as_str()), *ty);
            }
            pending.extend(bases.iter().map(String::as_str));
        }
        let keys: Vec<_> = declarations
            .keys()
            .map(|(owner, name)| format!("{owner}.{name}"))
            .collect();
        let mut label_keys = keys.clone();
        label_keys.extend(["root.type".to_string(), "root.tags".to_string()]);
        let labels = distinct_labels(&label_keys);
        for (key, value) in fields.iter().filter(|(k, _)| k.as_str() != "tags") {
            let (owner, name) = key
                .rsplit_once('.')
                .ok_or_else(|| format!("undeclared or read-only property {key:?}"))?;
            let (ty, inline) = declarations
                .get(&(owner, name))
                .ok_or_else(|| format!("undeclared property {key:?}"))?
                .settings();
            let value = ty
                .display(value)
                .ok_or_else(|| format!("{key}: expected {ty:?}"))?;
            assignment.properties.push(TagProperty {
                inline,
                key: key.clone(),
                label: labels[key.as_str()].to_owned(),
                value,
            });
        }
        assignment.member_keys = keys;
        Ok(assignment)
    }

    /// Validate a replacement against the current assignment and its declaration.
    pub fn parse_edit(
        &self,
        fields: &Fields,
        key: &str,
        draft: &str,
    ) -> Result<FieldValue, String> {
        let assignment = self.assignment(fields)?;
        if !assignment
            .properties
            .iter()
            .any(|property| property.key == key)
        {
            return Err(format!("no writable property {key:?}"));
        }
        let ty = key
            .rsplit_once('.')
            .and_then(|(id, name)| self.declaration(id)?.1.get(name))
            .ok_or_else(|| format!("unknown declaration {key:?}"))?;
        ty.settings()
            .0
            .parse(draft)
            .ok_or_else(|| format!("{key}: expected {ty:?}"))
    }
}

/// Shortest distinguishing suffixes among the supplied declaration keys.
pub fn distinct_labels(keys: &[String]) -> BTreeMap<&str, &str> {
    let mut counts = BTreeMap::<&str, usize>::new();
    for key in keys {
        for (dot, _) in key.match_indices('.') {
            *counts.entry(&key[dot + 1..]).or_default() += 1;
        }
        *counts.entry(key).or_default() += 1;
    }
    keys.iter()
        .map(|key| {
            let label = key
                .rmatch_indices('.')
                .map(|(dot, _)| &key[dot + 1..])
                .find(|suffix| counts[suffix] == 1)
                .unwrap_or(key);
            (key.as_str(), label)
        })
        .collect()
}
