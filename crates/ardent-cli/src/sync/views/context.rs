use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ardent_core::outline::Outline;
use ardent_core::structure::Structure;
use ardent_core::view::{AnchorIndex, ParentMoves, ViewEntry};
use ardent_core::{layout, yaml};
use ardent_format::{Backlink, MAX_SOURCE_BYTES, ViewHost, ViewPlugin};
use serde::{Deserialize, Serialize};

use super::{Candidates, Files, plugin_name, read_regular};
use crate::sync::{Report, hash_part, source};

const RECORD_SCHEMA: u32 = 1;
const RECORD: &str = "cache/verified/views/project.yaml";

/// All inputs visible to the component, including other entries whose summaries it can query.
#[derive(Default)]
pub(super) struct Context {
    pub outlines: Arc<BTreeMap<String, Outline>>,
    pub source_hashes: BTreeMap<String, String>,
    pub incomplete_children: bool,
    pub moved_parents: ParentMoves,
}

impl Context {
    pub fn index(&self) -> AnchorIndex<'_> {
        let mut index = AnchorIndex::new(
            self.outlines
                .iter()
                .map(|(path, outline)| (path.as_str(), outline)),
        )
        .with_moved_parents(&self.moved_parents);
        if self.incomplete_children {
            index.defer_missing_empty_nodes();
        }
        index
    }

    pub fn read(root: &Path, sources: &[(String, Option<String>)]) -> io::Result<Self> {
        let mut outlines = BTreeMap::new();
        let mut source_hashes = BTreeMap::new();
        for (path, error) in sources {
            if error.is_some() {
                continue;
            }
            let file = root.join(layout::structure_path(path));
            let text = io::read_to_string(source::open_regular(&file)?)?;
            let structure = Structure::from_yaml(&text).map_err(io::Error::other)?;
            if !structure.outline.matches_source_path(path) {
                continue;
            }
            source_hashes.insert(path.clone(), structure.stamp.hash);
            outlines.insert(path.clone(), structure.outline);
        }
        Ok(Self {
            outlines: Arc::new(outlines),
            source_hashes,
            incomplete_children: false,
            moved_parents: ParentMoves::default(),
        })
    }
}

fn common_inputs(
    report: &Report,
    plugins: &[ViewPlugin],
    complete: bool,
    strict: bool,
) -> blake3::Hasher {
    let mut hash = blake3::Hasher::new();
    let mut tag_hash = DefaultHasher::new();
    report.tag_definitions.hash(&mut tag_hash);
    hash.update(&tag_hash.finish().to_le_bytes());
    // A format can change the functions available to required formulas without changing a source.
    hash.update(b"entity-resolution-v51");
    hash.update(&[u8::from(strict)]);
    for format in &report.browse_formats {
        hash_part(&mut hash, format.name.as_bytes());
        hash_part(&mut hash, format.revision_hash.as_bytes());
    }
    if let Some(text) = &report.config_reference_source {
        hash_part(&mut hash, text.as_bytes());
    }
    hash.update(&[u8::from(complete)]);
    let revisions = report.values.revisions();
    hash.update(&(revisions.len() as u64).to_le_bytes());
    for (name, revision) in revisions {
        hash_part(&mut hash, name.as_bytes());
        hash_part(&mut hash, revision.as_bytes());
    }
    hash.update(&(plugins.len() as u64).to_le_bytes());
    for plugin in plugins {
        hash_part(&mut hash, plugin.name.as_bytes());
        hash_part(&mut hash, plugin.revision_hash.as_bytes());
    }
    hash
}

pub(super) fn signature(
    report: &Report,
    plugins: &[ViewPlugin],
    complete: bool,
    files: &Files,
    strict: bool,
) -> String {
    let mut hash = common_inputs(report, plugins, complete, strict);
    hash.update(&(report.structure_inputs.len() as u64).to_le_bytes());
    for (path, digest) in &report.structure_inputs {
        hash_part(&mut hash, path.as_bytes());
        hash.update(digest.as_bytes());
    }
    for (path, file) in files {
        if let Some(digest) = &file.digest {
            hash_part(&mut hash, path.as_os_str().as_encoded_bytes());
            hash_part(&mut hash, digest.as_bytes());
        }
    }
    hash.finalize().to_hex().to_string()
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Diagnostics {
    pub signature: String,
    pub invariants: Vec<String>,
    pub missing: Vec<(String, String, String)>,
}

pub(super) type FileRecords = BTreeMap<String, Diagnostics>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    schema: u32,
    pub signature: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub files: FileRecords,
    checksum: String,
}

fn checksum(signature: &str, warnings: &[String], files: &FileRecords) -> io::Result<String> {
    let mut hash = blake3::Hasher::new();
    serde_json::to_writer(&mut hash, &(signature, warnings, files)).map_err(io::Error::other)?;
    Ok(hash.finalize().to_hex().to_string())
}

pub(super) fn read(root: &Path) -> Option<Record> {
    let bytes = read_regular(root, Path::new(RECORD)).ok()?;
    let record = yaml::read::<Record>(std::str::from_utf8(&bytes).ok()?, RECORD_SCHEMA).ok()?;
    let expected = checksum(&record.signature, &record.warnings, &record.files).ok()?;
    (expected == record.checksum).then_some(record)
}

pub(super) fn save(
    root: &Path,
    signature: &str,
    warnings: &[String],
    files: FileRecords,
) -> io::Result<()> {
    let record = Record {
        schema: RECORD_SCHEMA,
        checksum: checksum(signature, warnings, &files)?,
        signature: signature.into(),
        warnings: warnings.to_vec(),
        files,
    };
    layout::write_atomic(root, RECORD, yaml::to_string(&record)?.as_bytes())
}

/// Unchanged files may be reused only after reconciliation has settled under the project lock.
pub(super) struct Checks {
    inputs: Option<blake3::Hasher>,
    previous: FileRecords,
    pub current: FileRecords,
}

impl Checks {
    pub fn new(report: &Report, complete: bool, files: &Files, previous: Option<Record>) -> Self {
        // View components can read arbitrary other outlines and backlinks.
        let independent = complete
            && report.views.is_empty()
            && report.conflicting_tag_nodes.is_empty()
            && files.iter().all(|(path, file)| {
                super::tags::is_tag_file(path)
                    && (file.digest.is_some() || file.view.entries.is_empty())
            });
        Self {
            inputs: independent.then(|| common_inputs(report, &[], complete, true)),
            previous: previous.map(|record| record.files).unwrap_or_default(),
            current: FileRecords::new(),
        }
    }

    pub fn signature(&self, report: &Report, files: &Files, file: &str) -> Option<String> {
        let mut hash = self.inputs.clone()?;
        hash_part(&mut hash, file.as_bytes());
        hash.update(report.structure_inputs.get(file)?.as_bytes());
        if let Some(digest) = files
            .get(&super::view_path(file, ardent_core::tags::TAG_VIEW))
            .and_then(|f| f.digest.as_ref())
        {
            hash_part(&mut hash, digest.as_bytes());
        }
        Some(hash.finalize().to_hex().to_string())
    }

    pub fn take(&mut self, file: &str, signature: &str) -> Option<Diagnostics> {
        self.previous
            .remove(file)
            .filter(|record| record.signature == signature)
    }
}

struct Incoming<'a> {
    file: &'a Path,
    view: &'a str,
    entry: &'a ViewEntry,
    targets: Vec<&'a str>,
    plugin: Option<usize>,
    summary: String,
    reads: BTreeSet<String>,
    failure: Option<String>,
}

impl Incoming<'_> {
    fn diagnostic(&self, reason: impl std::fmt::Display) -> String {
        format!(
            "{}: entry {} summary: {reason}",
            self.file.display(),
            self.entry.id.as_deref().unwrap_or("(without id)")
        )
    }
}

fn incoming<'a>(
    entries: impl IntoIterator<Item = (&'a Path, &'a ViewEntry)>,
    plugins: &[ViewPlugin],
    errors: &mut Vec<String>,
) -> io::Result<(Vec<Incoming<'a>>, usize)> {
    let mut rows = Vec::new();
    let mut room = MAX_SOURCE_BYTES;
    for (file, entry) in entries {
        let view = plugin_name(file)?;
        let plugin = plugins.iter().position(|p| p.name == view);
        let mut targets = Vec::new();
        let mut remaining = room;
        for link in entry.refs.iter().filter(|r| !r.status.is_orphan()) {
            let size =
                size_of::<Backlink>() + link.path.len() + entry.anchor.link.path.len() + view.len();
            let Some(rest) = remaining.checked_sub(size) else {
                errors.push(format!(
                    "{}: entry {} backlinks exceed the project snapshot limit",
                    file.display(),
                    entry.id.as_deref().unwrap_or("(without id)")
                ));
                targets.clear();
                break;
            };
            remaining = rest;
            targets.push(link.path.as_str());
        }
        if !targets.is_empty() {
            room = remaining;
            rows.push(Incoming {
                file,
                view,
                entry,
                targets,
                plugin,
                summary: String::new(),
                reads: BTreeSet::new(),
                failure: None,
            });
        }
    }
    Ok((rows, room))
}

fn set_snapshot(context: &Context, rows: &[Incoming<'_>], plugins: &mut [ViewPlugin]) {
    let mut backlinks = BTreeMap::<String, Vec<Backlink>>::new();
    for row in rows {
        for &target in &row.targets {
            backlinks
                .entry(target.to_owned())
                .or_default()
                .push(Backlink {
                    view: row.view.into(),
                    anchor: row.entry.anchor.link.path.clone(),
                    summary: row.summary.clone(),
                });
        }
    }
    let host = Arc::new(ViewHost {
        outlines: Arc::clone(&context.outlines),
        backlinks,
    });
    for plugin in plugins {
        plugin.set_host(Arc::clone(&host));
    }
}

/// Materialize backlink summaries before validation, using the same project snapshot for all calls in a round.
pub(super) fn install(
    context: &Context,
    candidates: &Candidates,
    plugins: &mut [ViewPlugin],
    errors: &mut Vec<String>,
) -> io::Result<()> {
    install_entries(
        context,
        candidates.iter().flat_map(|(path, entries)| {
            entries
                .iter()
                .map(move |candidate| (path.as_path(), &candidate.entry))
        }),
        plugins,
        errors,
        None,
    )
}

#[derive(Default)]
pub(super) struct Summaries {
    targets: BTreeMap<String, Vec<usize>>,
    rows: Vec<Summary>,
}

struct Summary {
    file: PathBuf,
    reads: BTreeSet<String>,
    failure: Option<String>,
}

impl Summaries {
    fn record(&mut self, row: Incoming<'_>) {
        for target in row.targets {
            self.targets
                .entry(target.to_owned())
                .or_default()
                .push(self.rows.len());
        }
        self.rows.push(Summary {
            file: row.file.to_owned(),
            reads: row.reads,
            failure: row.failure,
        });
    }

    /// Keep a pre-existing summary failure local unless the edit writes it or reads it transitively.
    pub fn contributors(
        mut self,
        affected: &BTreeSet<PathBuf>,
        mut reads: BTreeSet<String>,
        previous: &[String],
        errors: &mut Vec<String>,
    ) -> io::Result<BTreeSet<String>> {
        let mut files = affected.clone();
        let mut reached = vec![false; self.rows.len()];
        for (i, row) in self.rows.iter_mut().enumerate() {
            if affected.contains(&row.file) {
                reached[i] = true;
                reads.extend(std::mem::take(&mut row.reads));
            }
        }
        while let Some(target) = reads.pop_first() {
            for i in self.targets.remove(&target).into_iter().flatten() {
                if !reached[i] {
                    reached[i] = true;
                    reads.extend(std::mem::take(&mut self.rows[i].reads));
                    files.insert(self.rows[i].file.clone());
                }
            }
        }
        for (row, used) in self.rows.into_iter().zip(reached) {
            if let Some(message) = row.failure
                && (used || !previous.contains(&message))
            {
                errors.push(message);
            }
        }
        files
            .iter()
            .map(|file| plugin_name(file).map(str::to_owned))
            .collect()
    }
}

pub(super) fn install_entries<'a>(
    context: &Context,
    entries: impl IntoIterator<Item = (&'a Path, &'a ViewEntry)>,
    plugins: &mut [ViewPlugin],
    errors: &mut Vec<String>,
    mut summaries: Option<&mut Summaries>,
) -> io::Result<()> {
    const MAX_ROUNDS: usize = 32;
    if plugins.is_empty() {
        return Ok(());
    }
    let (mut rows, room) = incoming(entries, plugins, errors)?;
    // An acyclic chain of n summaries settles in at most n updates and one comparison.
    let rounds = (rows.len() + 1).min(MAX_ROUNDS);
    'settle: for _ in 0..2 {
        for round in 0..rounds {
            set_snapshot(context, &rows, plugins);
            let mut remaining = room;
            let mut changed = false;
            for row in &mut rows {
                let Some(index) = row.plugin else { continue };
                let result = plugins[index].summary(&row.entry.fields);
                if summaries.is_some() {
                    row.reads = plugins[index].take_backlink_reads();
                }
                let next = match result {
                    Ok(text) => {
                        if let Some(rest) =
                            remaining.checked_sub(text.len().saturating_mul(row.targets.len()))
                        {
                            remaining = rest;
                            text
                        } else {
                            row.failure =
                                Some(row.diagnostic("result exceeds the project snapshot limit"));
                            row.plugin = None;
                            String::new()
                        }
                    }
                    Err(err) => {
                        row.failure = Some(row.diagnostic(err));
                        row.plugin = None;
                        String::new()
                    }
                };
                if next != row.summary {
                    changed = true;
                    if round + 1 == rounds && row.plugin.is_some() {
                        row.failure = Some(row.diagnostic("backlink summaries did not converge"));
                        row.plugin = None;
                        row.summary.clear();
                    } else {
                        row.summary = next;
                    }
                }
            }
            if !changed {
                break 'settle;
            }
        }
        // With unstable summaries suppressed, recompute the entries that depended on them.
        set_snapshot(context, &rows, plugins);
    }
    for row in rows {
        if let Some(trace) = &mut summaries {
            trace.record(row);
        } else if let Some(message) = row.failure {
            errors.push(message);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::super::Candidate;
    use super::*;
    use ardent_core::view::{FieldValue, Fields, ViewFile};
    use ardent_format::InstalledPackages;

    #[test]
    fn summaries_follow_dependencies_and_isolate_traps_and_cycles()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let root = directory.path();
        let package = root.join("plugins/test-view");
        fs::create_dir_all(&package)?;
        fs::write(
            package.join("plugin.yaml"),
            "schema: 1
name: test-view
version: 0.1.0
kind: view
component: view.wasm
",
        )?;
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../ardent-format/tests/components/test-view.wasm"),
            package.join("view.wasm"),
        )?;
        let mut plugins = [InstalledPackages::discover(root)?
            .load_view("test-view")?
            .ok_or("missing view")?];
        let mut entries = Vec::new();
        let file = PathBuf::from("views/notes.md/test-view.yaml");
        for (index, (target, fields)) in [
            ("a", "{text: 'Via ', summary-target: b}"),
            ("b", "{text: Leaf}"),
            ("c", "{text: Loop, summary-target: c}"),
            ("d", "{summary-error: Trap}"),
        ]
        .into_iter()
        .enumerate()
        {
            let text = format!(
                "schema: 1
entries:
  - id: '{index:010}'
    anchor: {{path: notes.md, status: confirmed, fingerprint: '0000000000000000'}}
    fields: {fields}
    refs:
      - {{path: {target}, status: confirmed, fingerprint: '0000000000000000'}}
"
            );
            let view = ViewFile::from_yaml(&text)?;
            for entry in view.entries {
                entries.push(Candidate {
                    entry,
                    destination: file.clone(),
                    valid: true,
                    selected: true,
                });
            }
        }
        let context = Context {
            outlines: Arc::default(),
            source_hashes: BTreeMap::new(),
            incomplete_children: false,
            moved_parents: ParentMoves::default(),
        };
        let mut errors = Vec::new();
        install(
            &context,
            &Candidates::from([(file, entries)]),
            &mut plugins,
            &mut errors,
        )?;
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert!(errors.iter().any(|message| {
            message.contains("0000000002 summary: backlink summaries did not converge")
        }));
        assert!(
            errors
                .iter()
                .any(|message| message.contains("0000000003 summary: component runtime:"))
        );
        for (target, expected) in [("a", "Via Leaf"), ("b", "Leaf"), ("c", ""), ("d", "")] {
            let checked = plugins[0].check(&Fields::from([(
                "target".into(),
                FieldValue::Text(target.into()),
            )]))?;
            assert_eq!(
                checked.get("link-summary"),
                Some(&FieldValue::Text(expected.into()))
            );
        }
        Ok(())
    }

    #[test]
    fn view_verification_hashes_only_reuse_independent_complete_inputs()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let mut report = Report::default();
        let files = Files::new();
        let name = "notes.md";
        report
            .structure_inputs
            .insert(name.into(), blake3::hash(b"notes"));
        let checks = Checks::new(&report, true, &files, None);
        let signature = checks
            .signature(&report, &files, name)
            .ok_or("missing signature")?;
        let saved = Diagnostics {
            signature: signature.clone(),
            ..Default::default()
        };
        save(
            root.path(),
            "project",
            &[],
            FileRecords::from([(name.into(), saved)]),
        )?;
        report
            .structure_inputs
            .insert("other.md".into(), blake3::hash(b"changed"));
        let mut checks = Checks::new(&report, true, &files, read(root.path()));
        assert_eq!(
            checks.signature(&report, &files, name).as_ref(),
            Some(&signature)
        );
        assert!(checks.take(name, &signature).is_some());
        assert!(
            Checks::new(&report, false, &files, None)
                .signature(&report, &files, name)
                .is_none()
        );
        report.config_reference_source = Some("changed".into());
        assert_ne!(
            Checks::new(&report, true, &files, None)
                .signature(&report, &files, name)
                .as_ref(),
            Some(&signature)
        );
        let package = root.path().join("plugins/test-view");
        fs::create_dir_all(&package)?;
        fs::write(
            package.join("plugin.yaml"),
            "schema: 1\nname: test-view\nversion: 0.1.0\nkind: view\ncomponent: view.wasm\n",
        )?;
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../ardent-format/tests/components/test-view.wasm"),
            package.join("view.wasm"),
        )?;
        report.views.push(
            InstalledPackages::discover(root.path())?
                .load_view("test-view")?
                .ok_or("missing view")?,
        );
        assert!(
            Checks::new(&report, true, &files, None)
                .signature(&report, &files, name)
                .is_none()
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn view_verification_hashes_never_read_or_overwrite_a_symlink_target() -> io::Result<()> {
        use std::os::unix::fs as unix;
        let root = tempfile::tempdir()?;
        let path = root.path().join(RECORD);
        save(root.path(), "old", &[], FileRecords::new())?;
        let outside = root.path().join("authored.yaml");
        fs::rename(&path, &outside)?;
        let original = fs::read(&outside)?;
        unix::symlink(&outside, &path)?;
        assert!(read(root.path()).is_none());
        let _ = save(root.path(), "new", &[], FileRecords::new());
        assert_eq!(fs::read(&outside)?, original);
        Ok(())
    }

    #[test]
    fn view_verification_hashes_reject_modified_file_diagnostics() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let files = FileRecords::from([(
            "notes.md".into(),
            Diagnostics {
                signature: "unchanged".into(),
                invariants: vec!["Has children".into()],
                missing: vec![],
            },
        )]);
        save(root.path(), "abc", &[], files)?;
        let mut record = read(root.path()).expect("valid record");
        record
            .files
            .get_mut("notes.md")
            .expect("file")
            .invariants
            .clear();
        layout::write_atomic(root.path(), RECORD, yaml::to_string(&record)?.as_bytes())?;
        assert!(read(root.path()).is_none());
        Ok(())
    }

    #[test]
    fn view_verification_hashes_replay_only_matching_requirement_warnings() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let plugin_record = Path::new("cache/verified/stored-views.yaml");
        layout::write_atomic(root.path(), plugin_record, b"package verification")?;
        let warnings = vec!["notes.md#One: issue.due: required value is missing".to_owned()];
        fn cached(root: &Path, signature: &str) -> Option<Vec<String>> {
            read(root)
                .filter(|record| record.signature == signature)
                .map(|record| record.warnings)
        }
        save(root.path(), "abc", &warnings, FileRecords::new())?;
        assert_eq!(cached(root.path(), "abc"), Some(warnings));
        assert_eq!(cached(root.path(), "def"), None);
        save(root.path(), "abc", &[], FileRecords::new())?;
        assert_eq!(
            fs::read(root.path().join(plugin_record))?,
            b"package verification"
        );
        assert_eq!(cached(root.path(), "abc"), Some(Vec::new()));
        assert!(cached(root.path(), "def").is_none());
        let path = root.path().join(RECORD);
        let record = fs::read_to_string(&path)?;
        assert_eq!(record.lines().count(), 3);
        fs::write(
            path,
            format!(
                "{record}summaries: {{entry: text}}
"
            ),
        )?;
        assert!(cached(root.path(), "abc").is_none());
        Ok(())
    }
}
