//! Read stored entries under the sync lock. Resolve them against the outline revision shown by the browser.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ardent_core::layout;
use ardent_core::properties::NodeProperties;
use ardent_core::structure::{self, Structure};
use ardent_core::view::ViewFile;
use ardent_format::{MAX_SOURCE_BYTES, ViewPlugin};

use super::source;

fn view_path(source: &str, plugin: &str) -> PathBuf {
    Path::new("views")
        .join(source)
        .join(format!("{plugin}.yaml"))
}

pub(super) fn validate_entries(
    root: &Path,
    source: &str,
    plugin: &mut ViewPlugin,
    errors: &mut Vec<String>,
) {
    let path = view_path(source, &plugin.name);
    let bytes = match read_regular(root, &path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return,
        Err(err) => {
            errors.push(format!("{}: {err}", root.join(path).display()));
            return;
        }
    };
    let record_path = Path::new("cache/verified").join(&path);
    let hash = structure::content_hash(&bytes);
    let record = format!(
        "schema: 1\ninterface: ardent:plugin/stored@0.1.0\ncomponent_hash: {}\nview_hash: {hash}\n",
        plugin.component_hash
    );
    if read_regular(root, &record_path).is_ok_and(|saved| saved == record.as_bytes()) {
        return;
    }
    let file = root.join(&path);
    let entries = match parse(&bytes) {
        Ok(view) => view.entries,
        Err(err) => {
            errors.push(format!("{}: {err}", file.display()));
            return;
        }
    };
    let before = errors.len();
    for entry in entries {
        if let Err(error) = plugin.check(&entry.fields) {
            errors.push(format!("{}: entry {:?}: {error}", file.display(), entry.id));
        }
    }
    if errors.len() == before
        && let Err(err) = layout::write_atomic(root, &record_path, record.as_bytes())
    {
        errors.push(format!("{}: {err}", root.join(record_path).display()));
    }
}

fn parse(bytes: &[u8]) -> io::Result<ViewFile> {
    let text = std::str::from_utf8(bytes).map_err(io::Error::other)?;
    ViewFile::from_yaml(text).map_err(io::Error::other)
}

fn read_regular(root: &Path, relative: &Path) -> io::Result<Vec<u8>> {
    // View files can arrive in a clone. Only traverse real directories inside .ardent.
    let mut path = root.to_owned();
    for part in relative.parent().into_iter().flat_map(Path::components) {
        path.push(part);
        if !path.symlink_metadata()?.is_dir() {
            return Err(io::Error::other(format!(
                "{} is not a directory",
                path.display()
            )));
        }
    }
    let path = root.join(relative);
    if !path.symlink_metadata()?.is_file() {
        return Err(io::Error::other("expected a regular view file"));
    }
    let file = source::open_regular(&path)?;
    let size = file.metadata()?.len();
    source::read(file, size, MAX_SOURCE_BYTES)
}

pub(crate) fn properties(
    views: &mut [ViewPlugin],
    root: &Path,
    path: &str,
    structure: &Structure,
    source: Arc<NodeProperties>,
) -> Arc<NodeProperties> {
    let mut combined = Arc::clone(&source);
    for plugin in views {
        let Ok(file) =
            read_regular(root, &view_path(path, &plugin.name)).and_then(|bytes| parse(&bytes))
        else {
            continue;
        };
        for entry in file.entries {
            let Some(index) = entry.anchor.target(&structure.outline) else {
                continue;
            };
            let props = source.get(&index).map(Vec::as_slice).unwrap_or_default();
            if let Ok(fields) = plugin.check(&entry.fields)
                && let Ok(values) = plugin.properties(&fields, &structure.stamp.format, props)
                && !values.is_empty()
            {
                Arc::make_mut(&mut combined)
                    .entry(index)
                    .or_default()
                    .extend(values);
            }
        }
    }
    combined
}
