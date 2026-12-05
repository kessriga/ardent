//! Tag references and the input spellings used by earlier project files and format catalogs.
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::TagApplication;

/// A declaration may inherit a tag directly or specify whether its instances must apply it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(untagged)]
pub enum TagReference {
    Prototype(String),
    Application(TagApplication),
}

impl From<String> for TagReference {
    fn from(id: String) -> Self {
        Self::Prototype(id)
    }
}

impl From<&str> for TagReference {
    fn from(id: &str) -> Self {
        Self::Prototype(id.to_owned())
    }
}

impl TagReference {
    pub fn id(&self) -> &str {
        match self {
            Self::Prototype(id) => id,
            Self::Application(edge) => &edge.tag,
        }
    }

    pub(super) fn contributes(&self) -> bool {
        !matches!(self, Self::Application(edge) if !edge.required)
    }
}

pub(super) fn read_tags<'de, D: Deserializer<'de>>(
    input: D,
) -> Result<Vec<TagReference>, D::Error> {
    #[derive(Deserialize)]
    struct Lists {
        #[serde(default)]
        tags: Vec<TagReference>,
        #[serde(default, rename = "tag-applications")]
        applications: Vec<TagApplication>,
    }
    let mut lists = Lists::deserialize(input)?;
    lists.tags.extend(
        lists
            .applications
            .into_iter()
            .map(TagReference::Application),
    );
    Ok(lists.tags)
}

pub(super) fn write_tags<S: Serializer>(
    tags: &[TagReference],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    struct List<'a> {
        #[serde(skip_serializing_if = "<[TagReference]>::is_empty")]
        tags: &'a [TagReference],
    }
    List { tags }.serialize(serializer)
}

#[derive(Deserialize)]
struct Finality {
    #[serde(default, rename = "final", deserialize_with = "flag")]
    final_value: Option<bool>,
    #[serde(
        default,
        rename = "allow-custom-children",
        alias = "allow_custom_children",
        deserialize_with = "flag"
    )]
    children: Option<bool>,
    #[serde(
        default,
        rename = "allow-custom-properties",
        alias = "allow_custom_properties",
        deserialize_with = "flag"
    )]
    properties: Option<bool>,
}

fn flag<'de, D: Deserializer<'de>>(input: D) -> Result<Option<bool>, D::Error> {
    bool::deserialize(input).map(Some)
}

fn read_final<'de, D: Deserializer<'de>>(input: D, default_final: bool) -> Result<bool, D::Error> {
    let prior = Finality::deserialize(input)?;
    if let Some(value) = prior.final_value {
        if prior.children.is_some() || prior.properties.is_some() {
            return Err(D::Error::custom(
                "use final or the legacy extension permissions, not both",
            ));
        }
        return Ok(value);
    }
    Ok(!prior.children.unwrap_or(!default_final) || !prior.properties.unwrap_or(!default_final))
}

pub(super) fn project_final<'de, D: Deserializer<'de>>(input: D) -> Result<bool, D::Error> {
    read_final(input, false)
}
pub(super) fn format_final<'de, D: Deserializer<'de>>(input: D) -> Result<bool, D::Error> {
    read_final(input, true)
}

pub(super) fn write_final<S: Serializer>(value: &bool, serializer: S) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    struct Flag {
        #[serde(rename = "final")]
        value: bool,
    }
    Flag { value: *value }.serialize(serializer)
}
