//! Cache verified declarations. Kinds inferred from source files still follow the current scan.
use std::collections::BTreeMap;
use std::path::Path;

use ardent_core::{layout, tags::FormatTag, yaml};
use ardent_format::{FormatPlugin, RuntimeError};
use serde::{Deserialize, Serialize};

use crate::sync::source;

const SCHEMA: u32 = 9;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    schema: u32,
    revision_hash: String,
    declarations: BTreeMap<String, FormatTag>,
}

pub(super) fn declarations(
    dir: &Path,
    plugin: &mut FormatPlugin,
    errors: &mut Vec<String>,
) -> Result<BTreeMap<String, FormatTag>, RuntimeError> {
    let path = format!("cache/verified/tags/{}.yaml", plugin.name);
    if let Ok(bytes) = source::read_relative(dir, Path::new(&path))
        && let Ok(text) = std::str::from_utf8(&bytes)
        && let Ok(record) = yaml::read::<Record>(text, SCHEMA)
        && record.revision_hash == plugin.revision_hash
    {
        return Ok(record.declarations);
    }
    let record = Record {
        schema: SCHEMA,
        revision_hash: plugin.revision_hash.clone(),
        declarations: plugin.tag_definitions()?,
    };
    if let Err(error) =
        yaml::to_string(&record).and_then(|text| layout::write_atomic(dir, &path, text.as_bytes()))
    {
        errors.push(format!("{}: {error}", dir.join(path).display()));
    }
    Ok(record.declarations)
}
