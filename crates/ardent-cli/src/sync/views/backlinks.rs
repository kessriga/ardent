use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::time::SystemTime;

use ardent_core::{layout, yaml};
use serde::Serialize;

use super::{Files, files, read_regular};
use crate::tracked;

const INDEX: &str = "cache/backlinks.yaml";

#[derive(Serialize)]
struct Index<'a> {
    schema: u32,
    view_files: BTreeMap<&'a str, Stamp<'a>>,
    targets: BTreeMap<&'a str, Vec<Link<'a>>>,
}

#[derive(Serialize)]
struct Stamp<'a> {
    size: u64,
    #[serde(with = "yaml::timestamp")]
    mtime: SystemTime,
    hash: &'a str,
}

#[derive(Serialize)]
struct Link<'a> {
    entry: &'a str,
    file: &'a str,
    view: &'a str,
    link: &'static str,
}

pub(in crate::sync) fn rebuild_missing(root: &Path) -> io::Result<()> {
    if root.join(INDEX).try_exists()? || !files::pending_endpoints(root)?.is_empty() {
        return Ok(());
    }
    let mut errors = Vec::new();
    let (files, unreadable) = files::discover(root, Default::default(), &mut errors)?;
    // Let sync report invalid views. A partial index would hide their links.
    if errors.is_empty() && unreadable.is_empty() {
        save(root, &files)?;
    }
    Ok(())
}

pub(super) fn save(root: &Path, files: &Files) -> io::Result<()> {
    // Path orders components. The index orders the complete slash-separated names by byte.
    let mut ordered = BTreeMap::new();
    for (path, stored) in files {
        if let Some(hash) = &stored.digest {
            let name =
                tracked::source_path(path).ok_or_else(|| io::Error::other("invalid view path"))?;
            ordered.insert(name, (path, hash, &stored.view));
        }
    }
    let mut index = Index {
        schema: 1,
        view_files: BTreeMap::new(),
        targets: BTreeMap::new(),
    };
    for (name, (path, hash, stored)) in &ordered {
        let (file, view) = name
            .strip_prefix("views/")
            .and_then(|s| s.strip_suffix(".yaml"))
            .and_then(|s| s.rsplit_once('/'))
            .ok_or_else(|| io::Error::other("invalid view path"))?;
        let metadata = root.join(path).symlink_metadata()?;
        index.view_files.insert(
            name,
            Stamp {
                size: metadata.len(),
                mtime: metadata.modified()?,
                hash,
            },
        );
        for row in &stored.entries {
            let Some(entry) = row.id.as_deref() else {
                continue;
            };
            let mut add = |target, link| {
                index.targets.entry(target).or_default().push(Link {
                    entry,
                    file,
                    view,
                    link,
                })
            };
            add(&row.anchor.link.path, "anchor");
            for reference in &row.refs {
                add(&reference.path, "ref");
            }
        }
    }
    let text = yaml::to_string(&index)?;
    if read_regular(root, Path::new(INDEX)).is_ok_and(|bytes| bytes == text.as_bytes()) {
        return Ok(());
    }
    layout::write_atomic(root, INDEX, text.as_bytes())
}
