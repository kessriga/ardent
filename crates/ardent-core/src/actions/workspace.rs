use std::collections::BTreeMap;
use std::io;
use std::ops::Range;
use std::str;

use serde::{Deserialize, Serialize};

use super::{ActionId, ActionParameter};
use crate::view::FieldValue;

/// A provider's concrete action after discovery resolves its target and grants.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceActionOffer {
    pub id: ActionId,
    pub node_path: String,
    pub granted_by: Vec<String>,
    pub arguments: Vec<ActionParameter>,
    /// Preview notes keyed by destination node path. Only the path is an argument.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub destination_effects: BTreeMap<String, Vec<String>>,
    pub result: String,
    pub enabled: bool,
}

/// A grant and the values accepted by that exact signature.
pub struct AuthorizedWorkspaceAction<'a> {
    offer: &'a WorkspaceActionOffer,
    values: Vec<FieldValue>,
}

impl<'a> AuthorizedWorkspaceAction<'a> {
    pub fn offer(&self) -> &'a WorkspaceActionOffer {
        self.offer
    }

    pub fn values(&self) -> &[FieldValue] {
        &self.values
    }
}

impl WorkspaceActionOffer {
    /// Bind one invocation to the unique enabled signature discovered on this node.
    pub fn authorize<'a>(
        offers: &'a [Self],
        id: &str,
        node_path: &str,
        values: &[String],
    ) -> io::Result<AuthorizedWorkspaceAction<'a>> {
        let mut matches = offers
            .iter()
            .filter(|offer| {
                offer.enabled
                    && !offer.granted_by.is_empty()
                    && offer.id.as_str() == id
                    && offer.node_path == node_path
            })
            .filter_map(|offer| {
                offer
                    .bind(values)
                    .map(|values| AuthorizedWorkspaceAction { offer, values })
            });
        match (matches.next(), matches.next()) {
            (Some(arguments), None) => Ok(arguments),
            (None, _) => Err(io::Error::other(format!(
                "No granted {id} action on {node_path} accepts these arguments."
            ))),
            _ => Err(io::Error::other(format!(
                "Ambiguous {id} action on {node_path}."
            ))),
        }
    }

    fn bind(&self, values: &[String]) -> Option<Vec<FieldValue>> {
        if self
            .arguments
            .get(values.len()..)?
            .iter()
            .any(|p| p.required)
        {
            return None;
        }
        self.arguments
            .iter()
            .zip(values)
            .map(|(parameter, value)| {
                parameter
                    .value_type
                    .parse_allowed(value, parameter.allowed_values.as_deref())
            })
            .collect()
    }
}

/// Exact contents of a reviewed span. Text retains its normal serialized form.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum ReplacementContent {
    Text(String),
    Bytes(Vec<u8>),
}

impl ReplacementContent {
    fn from_bytes(bytes: &[u8]) -> Self {
        match str::from_utf8(bytes) {
            Ok(text) => Self::Text(text.into()),
            Err(_) => Self::Bytes(bytes.to_vec()),
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Text(text) => text.as_bytes(),
            Self::Bytes(bytes) => bytes,
        }
    }
}

/// Project-relative paths of a file or directory move shown for approval.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewedMove {
    pub from: String,
    pub to: String,
}

/// One replacement in the reviewed source. Line and display character column are one-based.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewedReplacement {
    pub file: String,
    pub node: Option<String>,
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub column: usize,
    pub old: ReplacementContent,
    pub new: ReplacementContent,
}

impl ReviewedReplacement {
    pub fn from_range(
        file: &str,
        node: Option<&str>,
        source: &[u8],
        range: Range<usize>,
        new: &str,
    ) -> io::Result<Self> {
        let text = str::from_utf8(source).map_err(io::Error::other)?;
        if text.get(range.clone()).is_none() {
            return Err(io::Error::other(format!(
                "Invalid replacement range {range:?} in {file}."
            )));
        }
        Ok(Self::at(file, node, source, range, new.as_bytes()))
    }

    fn at(file: &str, node: Option<&str>, source: &[u8], range: Range<usize>, new: &[u8]) -> Self {
        let prefix = &source[..range.start];
        let line = prefix.iter().filter(|&&b| b == b'\n').count() + 1;
        let line_start = prefix.rsplit(|&b| b == b'\n').next().unwrap_or_default();
        Self {
            file: file.into(),
            node: node.map(str::to_owned),
            start: range.start,
            end: range.end,
            line,
            column: String::from_utf8_lossy(line_start).chars().count() + 1,
            old: ReplacementContent::from_bytes(&source[range]),
            new: ReplacementContent::from_bytes(new),
        }
    }

    /// Reduce a verified structural edit to its changed span without splitting a character.
    pub fn between(
        file: &str,
        node: Option<&str>,
        before: &[u8],
        after: &[u8],
    ) -> io::Result<Option<Self>> {
        if before == after {
            return Ok(None);
        }
        let prefix = before.iter().zip(after).take_while(|(a, b)| a == b).count();
        let start = scalar_bounds(before, prefix)
            .start
            .min(scalar_bounds(after, prefix).start);
        let suffix = before[prefix..]
            .iter()
            .rev()
            .zip(after[prefix..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let suffix = (before.len() - scalar_bounds(before, before.len() - suffix).end)
            .min(after.len() - scalar_bounds(after, after.len() - suffix).end);
        Ok(Some(Self::at(
            file,
            node,
            before,
            start..before.len() - suffix,
            &after[start..after.len() - suffix],
        )))
    }
}

// A cut through a UTF-8 scalar expands to its boundaries. Any other cut is already exact.
fn scalar_bounds(bytes: &[u8], cut: usize) -> Range<usize> {
    let mut start = cut.saturating_sub(3);
    let end = bytes.len().min(cut.saturating_add(3));
    for chunk in bytes[start..end].utf8_chunks() {
        let text = chunk.valid();
        if (start..start + text.len()).contains(&cut) {
            let at = cut - start;
            return start + text.floor_char_boundary(at)..start + text.ceil_char_boundary(at);
        }
        start += text.len() + chunk.invalid().len();
    }
    cut..cut
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tags::ValueType;

    #[test]
    fn only_a_granted_matching_signature_binds_typed_values() -> io::Result<()> {
        let mut offer = WorkspaceActionOffer {
            destination_effects: Default::default(),
            id: ActionId::Workspace("demo.set-priority".into()),
            node_path: "tasks.md#Today".into(),
            granted_by: vec!["demo.task".into()],
            arguments: vec![ActionParameter {
                value_type: ValueType::Integer,
                allowed_values: Some(vec![FieldValue::Integer(3)]),
                ..ActionParameter::required("priority", None)
            }],
            result: "edited node".into(),
            enabled: true,
        };
        let bind = |offer: &WorkspaceActionOffer, id: &str, values: &[&str]| {
            let values = values
                .iter()
                .map(|value| (*value).to_owned())
                .collect::<Vec<_>>();
            WorkspaceActionOffer::authorize(
                std::slice::from_ref(offer),
                id,
                &offer.node_path,
                &values,
            )
            .map(|call| call.values)
        };
        assert_eq!(
            bind(&offer, offer.id.as_str(), &["3"])?,
            [FieldValue::Integer(3)]
        );
        let mut other = offer.clone();
        other.arguments[0].value_type = ValueType::Boolean;
        let offers = [other, offer.clone()];
        let selected = WorkspaceActionOffer::authorize(
            &offers,
            offer.id.as_str(),
            &offer.node_path,
            &["3".into()],
        )?;
        assert_eq!(selected.offer(), &offer);
        assert_eq!(selected.values(), [FieldValue::Integer(3)]);
        for values in [&[][..], &["three"], &["4"], &["3", "3"]] {
            assert!(bind(&offer, offer.id.as_str(), values).is_err());
        }
        assert!(bind(&offer, "set-priority", &["3"]).is_err());
        offer.enabled = false;
        assert!(bind(&offer, offer.id.as_str(), &["3"]).is_err());
        offer.enabled = true;
        offer.granted_by.clear();
        assert!(bind(&offer, offer.id.as_str(), &["3"]).is_err());
        Ok(())
    }

    #[test]
    fn structural_edits_reproduce_the_candidate_at_character_boundaries() -> io::Result<()> {
        for (original, candidate) in [
            ("", "new"),
            ("remove", ""),
            ("aé!", "aê!"),
            ("🧩\nλόγος", "🧩\nΛόγος"),
            ("aba", "ababa"),
        ] {
            let edit =
                ReviewedReplacement::between("f", None, original.as_bytes(), candidate.as_bytes())?
                    .expect("changed source");
            assert_eq!(
                &original.as_bytes()[edit.start..edit.end],
                edit.old.as_bytes()
            );
            assert!(matches!(edit.new, ReplacementContent::Text(_)));
            let mut actual = original.as_bytes().to_vec();
            actual.splice(edit.start..edit.end, edit.new.as_bytes().iter().copied());
            assert_eq!(actual, candidate.as_bytes());
        }
        assert!(ReviewedReplacement::between("f", None, b"a", b"a")?.is_none());
        Ok(())
    }

    #[test]
    fn structural_review_preserves_invalid_bytes_and_keeps_semantic_ranges_strict() -> io::Result<()>
    {
        let before = b"\xff\n\xff\xc3\xa9\xfe";
        let after = b"\xff\n\xff\xc3\xaa\xfe";
        let edit = ReviewedReplacement::between("f", None, before, after)?.expect("changed source");
        assert_eq!((edit.start, edit.end, edit.line, edit.column), (3, 5, 2, 2));
        assert_eq!(edit.old, ReplacementContent::Text("é".into()));
        assert_eq!(edit.new, ReplacementContent::Text("ê".into()));
        assert!(ReviewedReplacement::between("f", None, before, before)?.is_none());
        assert!(ReviewedReplacement::from_range("f", None, before, 3..5, "ê").is_err());

        for (original, candidate) in [
            (b"A\xed\xffZ".as_slice(), b"A\xee\xfeZ".as_slice()),
            (b"\x80", b""),
            (b"", b"\x80"),
            (b"\xff\xf0\x9f\xa7\xa9!", b"\xff\xf0\x9f\xa7\xaa!"),
            (b"\xff\xc3\xa9", b"\xff\xe2\x82\xa9"),
        ] {
            let edit = ReviewedReplacement::between("f", None, original, candidate)?
                .expect("changed source");
            assert_eq!(&original[edit.start..edit.end], edit.old.as_bytes());
            let mut actual = original.to_vec();
            actual.splice(edit.start..edit.end, edit.new.as_bytes().iter().copied());
            assert_eq!(actual, candidate);
            assert_eq!(
                serde_json::from_slice::<ReviewedReplacement>(&serde_json::to_vec(&edit)?)?,
                edit
            );
        }
        Ok(())
    }

    #[test]
    fn exact_replacement_reports_character_position_and_rejects_split_utf8() -> io::Result<()> {
        let text = "a\r\n🧩z";
        let edit = ReviewedReplacement::from_range("f", Some("f#n"), text.as_bytes(), 7..8, "y")?;
        assert_eq!(
            (edit.line, edit.column, edit.old.as_bytes()),
            (2, 2, b"z".as_slice())
        );
        assert_eq!(edit.node.as_deref(), Some("f#n"));
        assert!(ReviewedReplacement::from_range("f", None, text.as_bytes(), 4..8, "y").is_err());
        Ok(())
    }
}
