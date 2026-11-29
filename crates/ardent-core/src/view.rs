//! Stored view entries read from per-source YAML files. The host owns their anchors and the plugin owns their fields.

use indexmap::IndexMap;
use jiff::Timestamp;
use serde::Deserialize;

use crate::outline::Outline;
use crate::yaml::{self, ReadError};

/// Field order is part of the view plugin interface.
pub type Fields = IndexMap<String, FieldValue>;

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum FieldValue {
    Text(String),
    Number(f64),
    Flag(bool),
    Texts(Vec<String>),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewFile {
    #[serde(rename = "schema")]
    _schema: u32,
    pub entries: Vec<ViewEntry>,
}

impl ViewFile {
    pub fn from_yaml(text: &str) -> Result<Self, ReadError> {
        let view: Self = yaml::read(text, 1)?;
        for entry in &view.entries {
            entry
                .validate()
                .map_err(|reason| ReadError::Invalid(format!("entry {:?}: {reason}", entry.id)))?;
        }
        Ok(view)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewEntry {
    pub id: String,
    created: String,
    pub anchor: Anchor,
    pub fields: Fields,
    #[serde(default)]
    refs: Vec<Reference>,
}

impl ViewEntry {
    fn validate(&self) -> Result<(), &'static str> {
        const ALPHABET: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";
        if self.id.len() != 10 || !self.id.bytes().all(|b| ALPHABET.contains(&b)) {
            return Err("invalid id");
        }
        if !self.created.ends_with('Z') || self.created.parse::<Timestamp>().is_err() {
            return Err("invalid created timestamp");
        }
        self.anchor.validate()?;
        for reference in &self.refs {
            reference.validate()?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Status {
    Confirmed,
    Unconfirmed,
    Orphan,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    path: String,
    fingerprint: String,
    status: Status,
    was: Option<String>,
}

impl Reference {
    fn validate(&self) -> Result<(), &'static str> {
        if self.path.is_empty() {
            return Err("empty node path");
        }
        if self.fingerprint.len() != 16
            || !self
                .fingerprint
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        {
            return Err("invalid fingerprint");
        }
        if self.was.is_some() != (self.status == Status::Unconfirmed) {
            return Err("only an unconfirmed link must carry its previous path in was");
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    #[serde(flatten)]
    link: Reference,
    quote: Option<String>,
    lines: Option<String>,
}

impl Anchor {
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

    /// Looks up the display target in this source file. A surviving path takes precedence over the fingerprint.
    pub fn target(&self, outline: &Outline) -> Option<usize> {
        if self.link.status == Status::Orphan {
            return None;
        }
        let root = &outline.nodes.first()?.path;
        let suffix = self.link.path.strip_prefix(root)?;
        if !suffix.is_empty() && !suffix.starts_with('#') {
            return None;
        }
        outline
            .nodes
            .iter()
            .position(|node| node.path == self.link.path)
            .or_else(|| {
                outline
                    .nodes
                    .iter()
                    .enumerate()
                    .rev()
                    .filter(|(_, node)| node.fingerprint == self.link.fingerprint)
                    .max_by_key(|(_, node)| {
                        node.path
                            .bytes()
                            .zip(self.link.path.bytes())
                            .take_while(|(a, b)| a == b)
                            .count()
                    })
                    .map(|(index, _)| index)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outline::Node;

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
                range: 0..0,
                fingerprint: (*fingerprint).into(),
            })
            .collect();
        Outline { nodes }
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
    fn rejects_invalid_schema_fields_and_anchor_metadata() {
        for (from, to) in [
            ("schema: 1", "schema: 2"),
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
