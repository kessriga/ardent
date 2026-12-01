//! Connect the terminal browser to project discovery, sync, and the source files on disk.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use ardent_core::config::{self, BrowserPreferences, Config};
use ardent_core::layout::{self, ARDENT_DIR};
use ardent_core::properties::{NodeProperties, Property};
use ardent_core::structure::{self, Structure};
use ardent_core::tags;
use ardent_format::MAX_SOURCE_BYTES;
use ardent_tui::{BrowserUpdate, Document};

use crate::sync;

mod computed;
#[cfg(test)]
mod computed_tests;
mod details;
mod refresh;
mod theme;
mod watch;

use crate::sync::source;
use details::DocumentPlugins;
use refresh::{Preview, Refresh, Revision};
use theme::ThemeWatcher;

pub(crate) fn run(working_dir: &Path) -> io::Result<ExitCode> {
    ardent_tui::require_terminal()?;
    let root = sync::find_root(working_dir).map_err(|err| io::Error::other(err.to_string()))?;
    let (themes, palette) = ThemeWatcher::start(&root)?;
    let mut refresh = Refresh::start(root.clone())?;
    let initial = refresh.initial()?;
    let mut invalid_selector = false;
    let mut failed = initial.failed;
    let mut plugins = DocumentPlugins::new(initial.formats);
    plugins.views = initial.views;
    plugins.conflicting_tag_nodes = initial.conflicting_tag_nodes;
    plugins.tag_definitions = initial.tag_definitions;
    plugins.compilation_dir = initial.compilation_dir;
    let plugins = RefCell::new(plugins);
    let observed = Cell::new(None);
    let save_root = root.clone();
    ardent_tui::run_configured(
        initial.files,
        palette,
        user_preferences(crate::xdg::config_dir().as_deref()),
        |path| {
            open_document(&root, path, &mut plugins.borrow_mut(), |preview| {
                observed.set(Some(preview))
            })
        },
        |open_path| {
            if open_path.is_none() {
                plugins.borrow_mut().clear();
            }
            if let Some(update) = themes.ready()? {
                invalid_selector = update.invalid_selector;
                return Ok(Some(BrowserUpdate::Theme(update.palette)));
            }
            Ok(refresh.ready(open_path, observed.take())?.map(|update| {
                failed = update.failed;
                let mut plugins = plugins.borrow_mut();
                plugins.formats = update.formats;
                plugins.views = update.views;
                plugins.conflicting_tag_nodes = update.conflicting_tag_nodes;
                plugins.tag_definitions = update.tag_definitions;
                plugins.compilation_dir = update.compilation_dir;
                themes.recheck();
                BrowserUpdate::Files(update.files)
            }))
        },
        move |target, value, active| sync::views::save_edit(&save_root, target, value, active),
    )?;
    Ok(if failed || invalid_selector {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn user_preferences(user_dir: Option<&Path>) -> Result<BrowserPreferences, String> {
    let Some(dir) = user_dir else {
        return Ok(BrowserPreferences::default());
    };
    let path = dir.join(config::FILE_NAME);
    match fs::read_to_string(&path) {
        Ok(text) => BrowserPreferences::from_yaml(&text)
            .map_err(|error| format!("{}: browser: {error}", path.display())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(BrowserPreferences::default()),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

fn open_document(
    root: &Path,
    path: &str,
    plugins: &mut DocumentPlugins,
    observed: impl FnOnce(Preview),
) -> io::Result<Document> {
    // A successful definition save reloads the document before its watcher event arrives.
    let text = fs::read_to_string(root.join(ARDENT_DIR).join(config::FILE_NAME))?;
    let config = Config::browse_settings(&text).map_err(io::Error::other)?;
    plugins.computed.configure(
        config.computed.unwrap_or_default(),
        plugins.compilation_dir.as_deref(),
    );
    load(root, path, plugins, observed)
}

/// Read the source and its cached structure as a pair. A failed scan can leave an older structure
/// with ranges that still fit inside the current file. Only a matching source hash makes them usable.
fn load(
    root: &Path,
    path: &str,
    plugins: &mut DocumentPlugins,
    observed: impl FnOnce(Preview),
) -> io::Result<Document> {
    let cached = root.join(ARDENT_DIR).join(layout::structure_path(path));
    let structure = Structure::from_yaml(&io::read_to_string(source::open_regular(&cached)?)?)
        .map_err(io::Error::other)?;
    if !structure.outline.matches_source_path(path) {
        return Err(io::Error::other(
            "structure belongs to a different source file",
        ));
    }
    let file = match source::open_regular(&root.join(path)) {
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
            observed(Preview::recheck(path));
            return Err(err);
        }
        result => result?,
    };
    let metadata = file.metadata()?;
    let bytes = sync::source::read(file, metadata.len(), MAX_SOURCE_BYTES)?;
    let hash = structure::content_hash(&bytes);
    if hash != structure.stamp.hash {
        observed(Preview::recheck(path));
        return Err(io::Error::other(
            "source changed since its last successful scan",
        ));
    }
    if structure
        .outline
        .nodes
        .iter()
        .any(|node| bytes.get(node.range.clone()).is_none())
    {
        return Err(io::Error::other("node range is outside the source file"));
    }
    observed(Preview::loaded(
        path,
        Revision::from_source(&metadata, hash),
    ));
    let details = plugins.details(&structure.stamp, &bytes, &structure.outline);
    let mut stored = sync::views::StoredInputs::default();
    let (mut properties, mut edits) = sync::views::properties(
        &mut plugins.views,
        &root.join(ARDENT_DIR),
        path,
        &structure,
        details.properties.clone(),
        plugins
            .computed
            .matches(&structure.stamp.format)
            .then_some(&mut stored),
    );
    let inputs = computed::Inputs {
        properties: &details.properties,
        source_error: details.property_error.as_deref(),
        stored: &stored,
    };
    let mut presentation = plugins.computed.apply(
        &structure.stamp.format,
        &structure.outline,
        inputs,
        &mut properties,
    );
    edits.extend(presentation.edits);
    let mut declarations = BTreeMap::new();
    let (tags, diagnostics, custom_members) = sync::views::tag_properties(
        &root.join(ARDENT_DIR),
        path,
        &structure,
        (&plugins.tag_definitions, &plugins.conflicting_tag_nodes),
        &mut properties,
        &mut edits,
        &mut declarations,
    );
    presentation.diagnostics.extend(diagnostics);
    add_type_properties(
        &structure,
        &details,
        &custom_members,
        Arc::make_mut(&mut properties),
        &mut declarations,
    );
    Ok(Document {
        tags,
        declarations,
        names: presentation.names,
        diagnostics: presentation.diagnostics,
        highlights: details.highlights,
        properties,
        edits,
        outline: structure.outline,
        bytes,
    })
}

fn add_type_properties(
    structure: &Structure,
    details: &details::Details,
    custom_members: &BTreeMap<usize, Vec<String>>,
    properties: &mut NodeProperties,
    declarations: &mut BTreeMap<(usize, usize), String>,
) {
    for (node, item) in structure.outline.nodes.iter().enumerate() {
        let rows = properties.entry(node).or_default();
        if let Some(source_rows) = details.properties.get(&node) {
            for (row, property) in source_rows.iter().enumerate() {
                let key = details
                    .declarations
                    .get(&(node, row))
                    .cloned()
                    .unwrap_or_else(|| format!("{}.{}", item.type_tag, property.name));
                declarations.insert((node, row), key);
            }
        }
        declarations.insert((node, rows.len()), "root.type".to_owned());
        rows.push(Property {
            name: "type".into(),
            value: item.type_tag.clone(),
            inline: false,
        });
        let range = (node, 0)..=(node, usize::MAX);
        let mut keys: Vec<_> = declarations
            .range(range.clone())
            .map(|(_, key)| key.clone())
            .collect();
        keys.push("root.tags".into());
        keys.extend(custom_members.get(&node).into_iter().flatten().cloned());
        keys.extend(details.members.get(&node).into_iter().flatten().cloned());
        // A stored view or computed row may already use the short name.
        keys.extend(
            rows.iter()
                .enumerate()
                .filter(|(row, _)| !declarations.contains_key(&(node, *row)))
                .map(|(_, property)| property.name.clone()),
        );
        keys.sort_unstable();
        keys.dedup();
        let labels = tags::distinct_labels(&keys);
        for ((_, row), key) in declarations.range(range) {
            rows[*row].name = labels[key.as_str()].to_owned();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::highlight::Category;
    use ardent_core::outline::{Outline, ScannedNode};
    use ardent_core::structure::Stamp;
    use ardent_format::FormatPlugin;
    use std::fs;
    use std::sync::Arc;
    use std::time::SystemTime;

    #[test]
    fn refresh_reuses_details_only_for_matching_source_and_verified_format()
    -> Result<(), Box<dyn std::error::Error>> {
        let project = tempfile::tempdir()?;
        let dir = project.path().join(ARDENT_DIR);
        let installed = dir.join("plugins/markdown");
        fs::create_dir_all(&installed)?;
        let release = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/markdown");
        for file in ["format.wasm", "plugin.yaml"] {
            fs::copy(release.join(file), installed.join(file))?;
        }
        let mut plugin = FormatPlugin::load(&dir, "markdown")?.expect("installed Markdown package");
        let path = "sample.md";
        let source = b"# Title\n\n- [ ] One\n";
        let stamp = Stamp {
            size: source.len() as u64,
            mtime: SystemTime::UNIX_EPOCH,
            hash: structure::content_hash(source),
            format: plugin.name.clone(),
            format_version: plugin.version.clone(),
            format_hash: plugin.format_hash.clone(),
        };
        fs::write(project.path().join(path), source)?;
        let mut structure = Structure::new(stamp, plugin.outline(path, source)?);
        let mut plugins = DocumentPlugins::new(vec![plugin]);
        // A property group outside the supplied outline fails validation; highlighting still succeeds.
        let mut truncated = structure.outline.clone();
        truncated.nodes.truncate(1);
        let partial = plugins.details(&structure.stamp, source, &truncated);
        let retried = plugins.details(&structure.stamp, source, &truncated);
        assert_eq!(partial.highlights.len(), 1);
        assert!(Arc::ptr_eq(&partial.highlights, &retried.highlights));
        assert!(partial.properties.is_empty() && retried.properties.is_empty());
        let preview =
            |structure: &Structure, plugins: &mut DocumentPlugins| -> io::Result<Document> {
                layout::write_atomic(
                    &dir,
                    layout::structure_path(path),
                    structure.to_yaml()?.as_bytes(),
                )?;
                load(project.path(), path, plugins, |_| {})
            };
        let first = preview(&structure, &mut plugins)?;
        assert_eq!(first.highlights.len(), 1);
        assert!(Arc::ptr_eq(&partial.highlights, &first.highlights));
        let checkbox = |document: &Document| {
            assert_eq!(document.properties.len(), document.outline.nodes.len());
            let (&index, properties) = document
                .properties
                .iter()
                .find(|(_, rows)| rows.iter().any(|p| p.name == "checked"))
                .expect("checkbox properties");
            assert_eq!(document.outline.nodes[index].kind, "item");
            assert_eq!(
                document.outline.nodes[index].range,
                document.outline.nodes[index - 1].range
            );
            assert_eq!(properties[0].name, "checked");
            properties[0].value.clone()
        };
        assert_eq!(checkbox(&first), "false");
        // An unrelated save replaces the installed formats with freshly verified handles.
        plugins.formats = FormatPlugin::load(&dir, "markdown")?.into_iter().collect();
        let refreshed = preview(&structure, &mut plugins)?;
        assert!(Arc::ptr_eq(&first.highlights, &refreshed.highlights));
        assert_eq!(first.properties, refreshed.properties);
        let cached = plugins.details(&structure.stamp, source, &structure.outline);
        let reused = plugins.details(&structure.stamp, source, &structure.outline);
        assert!(Arc::ptr_eq(&cached.properties, &reused.properties));
        let formats = std::mem::take(&mut plugins.formats);
        let absent = preview(&structure, &mut plugins)?;
        assert!(absent.highlights.is_empty());
        assert!(
            absent
                .properties
                .values()
                .all(|rows| rows.len() == 1 && rows[0].name == "type")
        );
        plugins.formats = formats;
        let changed = b"A `code`\n\n- [x] One\n";
        fs::write(project.path().join(path), changed)?;
        assert!(preview(&structure, &mut plugins).is_err());
        structure.stamp.hash = structure::content_hash(changed);
        structure.outline = plugins.formats[0].outline(path, changed)?;
        let document = preview(&structure, &mut plugins)?;
        assert_eq!(checkbox(&document), "true");
        let changed_spans = document.highlights;
        assert_eq!(changed_spans[0].range, 2..8);
        assert_eq!(changed_spans[0].category, Category::Code);
        // An empty Wasm custom section gives the installed component a new digest.
        let component = installed.join("format.wasm");
        let mut rebuilt = fs::read(&component)?;
        rebuilt.extend_from_slice(&[0, 1, 0]);
        fs::write(component, &rebuilt)?;
        plugins.formats = FormatPlugin::load(&dir, "markdown")?.into_iter().collect();
        let plain = preview(&structure, &mut plugins)?;
        assert!(plain.highlights.is_empty());
        assert!(
            plain
                .properties
                .values()
                .all(|rows| rows.len() == 1 && rows[0].name == "type")
        );
        assert_eq!(plain.bytes, changed);
        structure.stamp.format_hash = structure::content_hash(&rebuilt);
        let refreshed = preview(&structure, &mut plugins)?;
        assert_eq!(checkbox(&refreshed), "true");
        assert!(!Arc::ptr_eq(&document.properties, &refreshed.properties));
        let updated = refreshed.highlights;
        assert_eq!(updated, changed_spans);
        assert!(!Arc::ptr_eq(&updated, &changed_spans));
        Ok(())
    }

    #[test]
    fn preview_uses_only_matching_source_bytes_and_valid_ranges() -> io::Result<()> {
        let project = tempfile::tempdir()?;
        let path = "notes.md";
        let source = "é\nhello";
        let child = ScannedNode {
            kind: "paragraph".into(),
            label: "hello".into(),
            range: 3..8,
            label_ranges: vec![],
            children: vec![],
        };
        let stamp = Stamp {
            size: 8,
            mtime: SystemTime::UNIX_EPOCH,
            hash: structure::content_hash(source.as_bytes()),
            format: "markdown".into(),
            format_version: "1".into(),
            format_hash: String::new(),
        };
        let mut structure = Structure::new(
            stamp,
            Outline::build("markdown", path, source.as_bytes(), &[child]),
        );
        let dir = project.path().join(ARDENT_DIR);
        fs::create_dir(&dir)?;
        let store = |s: &Structure| {
            layout::write_atomic(&dir, layout::structure_path(path), s.to_yaml()?.as_bytes())
        };
        let mut plugins = DocumentPlugins::default();
        store(&structure)?;
        assert!(load(project.path(), path, &mut plugins, |_| {}).is_err());
        fs::write(project.path().join(path), source)?;
        let document = load(project.path(), path, &mut plugins, |_| {})?;
        assert_eq!(
            document.bytes.get(document.outline.nodes[1].range.clone()),
            Some(b"hello".as_slice())
        );
        fs::write(project.path().join(path), "é\nworld")?;
        assert!(load(project.path(), path, &mut plugins, |_| {}).is_err());
        fs::write(project.path().join(path), source)?;
        structure.outline.nodes[1].range.end += 1;
        store(&structure)?;
        assert!(load(project.path(), path, &mut plugins, |_| {}).is_err());
        structure.outline = Outline::build("markdown", path, b"", &[]);
        structure.stamp.hash = structure::content_hash(b"");
        fs::write(project.path().join(path), "")?;
        store(&structure)?;
        assert_eq!(
            load(project.path(), path, &mut plugins, |_| {})?
                .outline
                .nodes[0]
                .range,
            0..0
        );
        Ok(())
    }
}
