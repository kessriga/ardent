//! Translate qualified guest references to the namespace published by its package.
use super::{RuntimeError, tag_segment};

#[derive(Clone, Copy)]
pub(crate) struct TagNamespace<'a> {
    pub package: &'a str,
    pub name: &'a str,
}

impl TagNamespace<'_> {
    pub fn tag(self, key: &str) -> Option<String> {
        let (prefix, local) = key.split_once('.')?;
        ((prefix == self.package || prefix == self.name) && tag_segment(local))
            .then(|| format!("{}.{local}", self.name))
    }

    pub fn property(self, key: &str) -> Result<String, RuntimeError> {
        if matches!(key, "system.root.name" | "system.node.content") {
            return Ok(key.to_owned());
        }
        let (owner, member) = key
            .rsplit_once('.')
            .filter(|(_, member)| tag_segment(member))
            .ok_or(RuntimeError::Invalid(
                "invalid qualified property reference",
            ))?;
        let owner = self.tag(owner).ok_or(RuntimeError::Invalid(
            "unknown namespace or tag in property reference",
        ))?;
        Ok(format!("{owner}.{member}"))
    }
}
