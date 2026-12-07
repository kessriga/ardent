//! A verified deletion gives its subtree a private address that surviving siblings cannot occupy.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Reference, Status};
use crate::outline;

pub(super) const PREFIX: &str = "#deleted/";

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DeletedSubtree {
    pub root: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fingerprints: BTreeMap<String, String>,
}

impl DeletedSubtree {
    pub fn is_valid(&self) -> bool {
        valid_id(&self.id)
            && original_path(&self.root)
            && self
                .fingerprints
                .iter()
                .all(|(path, print)| self.contains(path) && super::valid_fingerprint(print))
    }

    /// Capture a previously unrecorded reference using the verified pre-deletion outline.
    pub fn reference(&self, path: &str) -> Option<Reference> {
        Some(Reference {
            path: self.address(path)?,
            fingerprint: self.fingerprints.get(path)?.clone(),
            status: Status::Deleted,
            was: None,
        })
    }

    /// Retain the former canonical path inside a deletion-specific address.
    pub fn address(&self, path: &str) -> Option<String> {
        (self.fingerprints.contains_key(path) && valid_id(&self.id) && self.contains(path))
            .then(|| format!("{PREFIX}{}/{path}", self.id))
    }

    /// Test lexical subtree membership before collecting the verified targets of a deletion.
    pub fn contains(&self, path: &str) -> bool {
        original_path(&self.root)
            && original_path(path)
            && std::iter::successors(Some(path), |node| outline::parent_path(node))
                .any(|node| node == self.root)
    }
}

/// Return the former canonical path stored in a reserved deletion address.
pub fn deleted_original_path(path: &str) -> Option<&str> {
    let (id, original) = path.strip_prefix(PREFIX)?.split_once('/')?;
    (valid_id(id) && original_path(original)).then_some(original)
}

fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn original_path(path: &str) -> bool {
    !path.is_empty() && !path.starts_with(['#', '/'])
}

impl Reference {
    /// Keep the fingerprint for inspection and permanently detach a verified deletion from live lookup.
    pub fn retire(&mut self, deleted: &DeletedSubtree) -> bool {
        let Some(address) = deleted.address(&self.path) else {
            return false;
        };
        self.path = address;
        self.status = Status::Deleted;
        self.was = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outline::Outline;

    #[test]
    fn deleted_addresses_follow_escaped_subtrees_and_cannot_name_live_files()
    -> Result<(), &'static str> {
        let outline = Outline::build("markdown", "#deleted/a.md", b"", &[]);
        let file = &outline.nodes[0].path;
        assert_eq!(file, r"\#deleted/a.md");
        let root = format!(r"{file}#A\/B");
        let child = format!("{root}/child");
        let print = "0123456789abcdef";
        let mut subtree = DeletedSubtree {
            root: root.clone(),
            id: "0123456789abcdef0123456789abcdef".into(),
            fingerprints: BTreeMap::from([
                (root.clone(), print.into()),
                (child.clone(), print.into()),
            ]),
        };
        assert!(subtree.is_valid());
        for path in [&root, &child] {
            let address = subtree.address(path);
            assert_eq!(
                address.as_deref().and_then(deleted_original_path),
                Some(path.as_str())
            );
        }
        assert_eq!(subtree.address(&format!(r"{root}\/child")), None);
        assert_eq!(deleted_original_path(file), None);
        for invalid in [
            "#deleted/abc/node",
            "#deleted/0123456789abcdef0123456789abcdef/",
            "#deleted/0123456789abcdef0123456789abcdef/#node",
        ] {
            assert_eq!(deleted_original_path(invalid), None);
        }
        let missing = format!("{root}/never-existed");
        assert!(subtree.contains(&missing));
        assert_eq!(subtree.address(&missing), None);
        let mut orphan = Reference {
            path: missing,
            fingerprint: print.into(),
            status: Status::Orphan,
            was: None,
        };
        let unchanged = orphan.clone();
        assert!(!orphan.retire(&subtree));
        assert_eq!(orphan, unchanged);
        subtree.fingerprints.insert(file.clone(), print.into());
        assert!(!subtree.is_valid());
        subtree.fingerprints = BTreeMap::from([(child.clone(), "invalid".into())]);
        assert!(!subtree.is_valid());
        subtree.fingerprints.insert(child.clone(), print.into());
        assert!(subtree.is_valid());
        let mut reference = subtree
            .reference(&child)
            .ok_or("missing captured reference")?;
        assert!(reference.validate().is_ok());
        reference.status = Status::Orphan;
        assert!(reference.validate().is_err());
        reference.status = Status::Deleted;
        reference.path = child;
        assert!(reference.validate().is_err());
        Ok(())
    }
}
