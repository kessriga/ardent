//! The YAML form that every file in `.ardent/` shares (spec `ardent-schemas`): block style with keys in the order of
//! the spec, a leading `schema` version, unknown keys rejected, and ranges and times as one-line strings.

use std::error::Error;
use std::fmt;
use std::io;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Why Ardent could not read a YAML file of `.ardent/`.
#[derive(Debug)]
pub enum ReadError {
    /// The text is not YAML, or its `schema` is not an integer.
    Syntax(String),
    /// The file has no `schema` key (`None`) or a version that this Ardent does not know.
    UnknownSchema(Option<u32>),
    /// The file has the known schema, but a key that the schema does not define or a value of the wrong type.
    Invalid(String),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(message) | Self::Invalid(message) => f.write_str(message),
            Self::UnknownSchema(None) => f.write_str("the file has no `schema` key"),
            Self::UnknownSchema(Some(version)) => write!(f, "unknown schema {version}"),
        }
    }
}

impl Error for ReadError {}

/// Reads `text` as a `T` when its `schema` is `schema`. The version is checked first, so a file from a newer Ardent
/// reports its version and not the first key that this version does not know.
pub fn read<T: DeserializeOwned>(text: &str, schema: u32) -> Result<T, ReadError> {
    read_with_options(text, schema, serde_saphyr::Options::default())
}

pub(crate) fn read_with_options<T: DeserializeOwned>(
    text: &str,
    schema: u32,
    options: serde_saphyr::Options,
) -> Result<T, ReadError> {
    #[derive(Deserialize)]
    struct Header {
        schema: Option<u32>,
    }

    let header: Header =
        serde_saphyr::from_str(text).map_err(|err| ReadError::Syntax(err.to_string()))?;
    if header.schema != Some(schema) {
        return Err(ReadError::UnknownSchema(header.schema));
    }
    serde_saphyr::from_str_with_options(text, options)
        .map_err(|err| ReadError::Invalid(err.to_string()))
}

/// Keep the current schema in memory even when an editable pre-release record used header 2.
pub(crate) fn project_schema<'de, D: serde::Deserializer<'de>>(input: D) -> Result<u32, D::Error> {
    match u32::deserialize(input)? {
        1 | 2 => Ok(1),
        version => Err(serde::de::Error::custom(format!(
            "unknown schema {version}"
        ))),
    }
}

/// Read a project config or view, including records written with the pre-release schema 2 header.
pub fn read_project_record<T: DeserializeOwned>(text: &str) -> Result<T, ReadError> {
    match read(text, 1) {
        Err(ReadError::UnknownSchema(Some(2))) => read(text, 2),
        result => result,
    }
    .map_err(|error| {
        if matches!(error, ReadError::Invalid(_))
            && text.contains("inherit-value")
            && text.contains("formula")
            && let Some(key) = conflicting_formula(text)
        {
            return ReadError::Invalid(format!(
                "{key}: conflicting formula and inherit-value settings"
            ));
        }
        error
    })
}

// Untagged member deserialization discards the inner error. Recover its owner only on failed reads.
fn conflicting_formula(text: &str) -> Option<String> {
    use serde_json::Value;
    let data: Value = serde_saphyr::from_str(text).ok()?;
    let tags = ["tag-definitions", "tag-extensions"]
        .into_iter()
        .filter_map(|section| data.get(section)?.as_object())
        .flatten()
        .map(|(id, tag)| (id.as_str(), tag));
    let entries = data
        .get("entries")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|entry| (entry["id"].as_str().unwrap_or("@self"), entry));
    for (owner, record) in tags.chain(entries) {
        if let Some(properties) = record["properties"].as_object()
            && let Some((name, _)) = properties.iter().find(|(_, member)| {
                member.get("formula").is_some() && member.get("inherit-value").is_some()
            })
        {
            return Some(format!("{owner}.{name}"));
        }
    }
    None
}

/// How to preserve string scalar types when sharing a document with a YAML reader.
pub enum StringQuoting {
    /// Use the ordinary YAML 1.2 spelling of project files.
    WhenNeeded,
    /// Quote all strings, including words such as `n` that YAML 1.1 treats as booleans.
    Always,
}

/// Writes `value` in the block style of the spec examples: lists indented under their key, and quotes only where YAML
/// needs them. A value that YAML cannot hold, such as a time outside years 0 to 9999, fails with `InvalidData`.
pub fn to_string<T: Serialize>(value: &T) -> io::Result<String> {
    to_string_with_quoting(value, StringQuoting::WhenNeeded)
}

/// Writes a block-style document using the selected string quoting rules.
pub fn to_string_with_quoting<T: Serialize>(
    value: &T,
    quoting: StringQuoting,
) -> io::Result<String> {
    let options = serde_saphyr::ser_options! {
        compact_list_indent: false,
        yaml_12: true,
        no_lang_directive: true,
        prefer_block_scalars: false,
        quote_all: matches!(quoting, StringQuoting::Always),
    };
    serde_saphyr::to_string_with_options(value, options)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err.to_string()))
}

/// A byte range or line range as the string `start..end`, half-open as in Rust.
pub(crate) mod range {
    use std::ops::Range;
    use std::str::FromStr;

    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(crate) fn parse<T: FromStr + Ord>(text: &str) -> Option<Range<T>> {
        let (start, end) = text.split_once("..")?;
        let range = start.parse().ok()?..end.parse().ok()?;
        (range.start <= range.end).then_some(range)
    }

    pub fn serialize<S: Serializer>(
        range: &Range<usize>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&format_args!("{}..{}", range.start, range.end))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Range<usize>, D::Error> {
        let text = String::deserialize(deserializer)?;
        parse(&text).ok_or_else(|| D::Error::custom(format!("{text:?} is not a range start..end")))
    }
}

/// A time as an RFC 3339 UTC timestamp with nine fraction digits, such as `2026-11-20T08:15:42.123456789Z`.
pub(crate) mod timestamp {
    use std::time::SystemTime;

    use jiff::Timestamp;
    use serde::de::Error as _;
    use serde::ser::Error as _;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(time: &SystemTime, serializer: S) -> Result<S::Ok, S::Error> {
        let timestamp = Timestamp::try_from(*time).map_err(S::Error::custom)?;
        serializer.collect_str(&format_args!("{timestamp:.9}"))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<SystemTime, D::Error> {
        let text = String::deserialize(deserializer)?;
        let timestamp: Timestamp = text.parse().map_err(D::Error::custom)?;
        SystemTime::try_from(timestamp).map_err(D::Error::custom)
    }
}
