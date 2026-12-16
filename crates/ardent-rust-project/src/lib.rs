//! Cargo target discovery and Rust name comparison shared by the component and verifier.
pub mod identifiers;
mod links;

use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};
use toml_edit::{Document, Item};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TargetKind {
    Library,
    Binary,
    Auxiliary,
    BuildScript,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Target {
    pub kind: TargetKind,
    pub edition: String,
    package_dir: String,
    /// Local imports mapped to reviewed library roots.
    pub dependencies: BTreeMap<String, String>,
    pub dev_dependencies: BTreeMap<String, String>,
    /// Imports whose root package is outside the reviewed graph.
    pub external: BTreeSet<String>,
}

#[derive(Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum DiscoveryError {
    Manifest { file: String, reason: String },
    Edition(String),
    OutsideProject(String),
    AmbiguousTarget(String),
    MissingDependency { file: String, name: String },
}

impl fmt::Display for DiscoveryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Manifest { file, reason } => write!(f, "{file}: {reason}"),
            Self::Edition(file) => write!(f, "Cannot establish Rust edition in {file}"),
            Self::OutsideProject(path) => {
                write!(f, "Cargo path is outside the reviewed project: {path}")
            }
            Self::MissingDependency { file, name } => {
                write!(
                    f,
                    "Incomplete Rust coverage: cannot resolve dependency {name} in {file}"
                )
            }
            Self::AmbiguousTarget(path) => write!(f, "Ambiguous Cargo target {path}"),
        }
    }
}

impl std::error::Error for DiscoveryError {}

type Manifests<'a> = BTreeMap<&'a str, Document<&'a str>>;
type Roots = BTreeMap<String, Target>;

/// Discover the crate roots present in the supplied snapshot. Paths are relative to the project.
pub fn targets<'a>(
    documents: impl Iterator<Item = (&'a str, &'a str)>,
) -> Result<Roots, DiscoveryError> {
    let mut manifests = Manifests::new();
    let mut sources = BTreeSet::new();
    for (path, text) in documents {
        if path.ends_with(".rs") {
            sources.insert(path);
        } else if let Some(dir) = path.strip_suffix("Cargo.toml")
            && (dir.is_empty() || dir.ends_with('/'))
        {
            let manifest = Document::parse(text).map_err(|e| DiscoveryError::Manifest {
                file: path.into(),
                reason: e.to_string(),
            })?;
            manifests.insert(dir, manifest);
        }
    }

    let mut roots = Roots::new();
    for (&dir, manifest) in &manifests {
        let Some(package) = manifest.get("package") else {
            continue;
        };
        let edition = edition(&manifests, dir, package)?;
        let mut discovery = Discovery {
            dir,
            edition,
            sources: &sources,
            roots: &mut roots,
        };
        let library = manifest.get("lib");
        if library.is_some() || package.get("autolib").and_then(Item::as_bool) != Some(false) {
            let path = library
                .and_then(|lib| lib.get("path"))
                .and_then(Item::as_str)
                .unwrap_or("src/lib.rs");
            let override_edition = library
                .and_then(|lib| lib.get("edition"))
                .and_then(Item::as_str);
            discovery.add(resolve(dir, path)?, TargetKind::Library, override_edition)?;
        }
        match package.get("build") {
            Some(build) if build.as_bool() == Some(false) => {}
            build => {
                let script = build.and_then(Item::as_str).unwrap_or("build.rs");
                discovery.add(resolve(dir, script)?, TargetKind::BuildScript, None)?;
            }
        }
        for (table, directory, flag) in [
            ("bin", "src/bin/", "autobins"),
            ("example", "examples/", "autoexamples"),
            ("test", "tests/", "autotests"),
            ("bench", "benches/", "autobenches"),
        ] {
            discovery.named_targets(manifest, package, table, directory, flag)?;
        }
    }
    links::connect(&manifests, &mut roots)?;
    Ok(roots)
}

struct Discovery<'a> {
    dir: &'a str,
    edition: &'a str,
    sources: &'a BTreeSet<&'a str>,
    roots: &'a mut Roots,
}

impl Discovery<'_> {
    fn add(
        &mut self,
        file: String,
        kind: TargetKind,
        edition: Option<&str>,
    ) -> Result<(), DiscoveryError> {
        if self.sources.contains(file.as_str()) {
            let target = Target {
                kind,
                edition: edition.unwrap_or(self.edition).into(),
                package_dir: self.dir.into(),
                dependencies: BTreeMap::new(),
                dev_dependencies: BTreeMap::new(),
                external: BTreeSet::new(),
            };
            if self.roots.insert(file.clone(), target).is_some() {
                return Err(DiscoveryError::AmbiguousTarget(file));
            }
        }
        Ok(())
    }

    fn named_targets(
        &mut self,
        manifest: &Document<&str>,
        package: &Item,
        table: &str,
        directory: &str,
        flag: &str,
    ) -> Result<(), DiscoveryError> {
        let kind = if table == "bin" {
            TargetKind::Binary
        } else {
            TargetKind::Auxiliary
        };
        let mut explicit = BTreeMap::new();
        let mut paths = BTreeSet::new();
        if let Some(targets) = manifest.get(table) {
            // Numeric indexing covers both [[bin]] and bin = [{ ... }].
            if !targets.is_array_of_tables() && !targets.is_array() {
                return Err(DiscoveryError::Manifest {
                    file: format!("{}Cargo.toml", self.dir),
                    reason: format!("Expected an array of {table} targets"),
                });
            }
            for target in (0usize..).map_while(|index| targets.get(index)) {
                let name = target.get("name").and_then(Item::as_str).ok_or_else(|| {
                    DiscoveryError::Manifest {
                        file: format!("{}Cargo.toml", self.dir),
                        reason: format!("Missing {table} name"),
                    }
                })?;
                let edition = target.get("edition").and_then(Item::as_str);
                let path = target.get("path").and_then(Item::as_str);
                explicit.insert(name, (path, edition));
                if let Some(path) = path {
                    let file = resolve(self.dir, path)?;
                    paths.insert(file.clone());
                    self.add(file, kind, edition)?;
                }
            }
        }
        let auto = package
            .get(flag)
            .and_then(Item::as_bool)
            .unwrap_or(self.edition != "2015" || explicit.is_empty());
        for &file in self.sources {
            let Some(name) = file
                .strip_prefix(self.dir)
                .and_then(|path| target_name(path, package, directory))
            else {
                continue;
            };
            if paths.contains(file) {
                continue;
            }
            let edition = match explicit.get(name) {
                Some((None, edition)) => *edition,
                None if auto => None,
                _ => continue,
            };
            self.add(file.into(), kind, edition)?;
        }
        Ok(())
    }
}

fn target_name<'a>(path: &'a str, package: &'a Item, directory: &str) -> Option<&'a str> {
    if directory == "src/bin/" && path == "src/main.rs" {
        return package.get("name")?.as_str();
    }
    let rest = path.strip_prefix(directory)?;
    let name = rest
        .strip_suffix("/main.rs")
        .or_else(|| rest.strip_suffix(".rs"))?;
    (!name.is_empty() && !name.contains('/') && !name.starts_with('.')).then_some(name)
}

// Lexical resolution keeps workspace and target paths inside the virtual project.
fn resolve(dir: &str, path: &str) -> Result<String, DiscoveryError> {
    let outside = || DiscoveryError::OutsideProject(format!("{dir}{path}"));
    if path.starts_with('/') || path.contains([':', '\\']) {
        return Err(outside());
    }
    let mut parts: Vec<_> = dir.split('/').filter(|part| !part.is_empty()).collect();
    for part in path.split('/') {
        match part {
            "." | "" => (),
            ".." => {
                parts.pop().ok_or_else(outside)?;
            }
            name => parts.push(name),
        }
    }
    Ok(parts.join("/"))
}

fn edition<'a>(
    manifests: &'a Manifests<'_>,
    dir: &'a str,
    package: &'a Item,
) -> Result<&'a str, DiscoveryError> {
    let missing = || DiscoveryError::Edition(format!("{dir}Cargo.toml"));
    let Some(value) = package.get("edition") else {
        return Ok("2015");
    };
    if value.get("workspace").and_then(Item::as_bool) != Some(true) {
        return value.as_str().ok_or_else(missing);
    }
    let (_, workspace) = workspace(manifests, dir, package)?.ok_or_else(missing)?;
    workspace
        .get("package")
        .and_then(|p| p.get("edition")?.as_str())
        .ok_or_else(missing)
}

fn workspace<'a>(
    manifests: &'a Manifests<'_>,
    dir: &'a str,
    package: &Item,
) -> Result<Option<(&'a str, &'a Item)>, DiscoveryError> {
    if let Some(explicit) = package.get("workspace") {
        let root = resolve(
            dir,
            explicit
                .as_str()
                .ok_or_else(|| DiscoveryError::Edition(format!("{dir}Cargo.toml")))?,
        )?;
        let key = if root.is_empty() {
            root
        } else {
            format!("{root}/")
        };
        return Ok(manifests
            .get_key_value(key.as_str())
            .and_then(|(&root, m)| Some((root, m.get("workspace")?))));
    }
    Ok(std::iter::successors(Some(dir), |d| parent(d))
        .find_map(|dir| Some((dir, manifests.get(dir)?.get("workspace")?))))
}

fn parent(dir: &str) -> Option<&str> {
    let path = dir.strip_suffix('/')?;
    Some(path.rfind('/').map_or("", |i| &path[..=i]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_automatic_and_explicit_targets() -> Result<(), DiscoveryError> {
        let roots = targets(
            [
                (
                    "Cargo.toml",
                    "[package]\nname='app'\nedition='2024'\n[[bin]]\nname='app'\npath='src/main.rs'\n",
                ),
                ("src/lib.rs", ""),
                ("src/main.rs", ""),
                ("src/bin/tool/main.rs", ""),
                ("src/bin/x.rs", ""),
                ("src/bin/tool/extra.rs", ""),
                ("src/bin/.hidden.rs", ""),
            ]
            .into_iter(),
        )?;
        assert_eq!(roots.len(), 4);
        assert_eq!(roots["src/lib.rs"].kind, TargetKind::Library);
        for path in ["src/main.rs", "src/bin/tool/main.rs", "src/bin/x.rs"] {
            assert_eq!(roots[path].kind, TargetKind::Binary);
        }
        Ok(())
    }

    #[test]
    fn explicit_workspace_overrides_the_nearest_manifest_without_escaping_the_snapshot()
    -> Result<(), DiscoveryError> {
        let check = |member| {
            targets(
                [
                    ("Cargo.toml", "[workspace.package]\nedition='2021'"),
                    ("other/Cargo.toml", "[workspace.package]\nedition='2024'"),
                    ("other/pkg/Cargo.toml", member),
                    ("other/pkg/src/lib.rs", ""),
                ]
                .into_iter(),
            )
        };
        let roots = check("[package]\nname='pkg'\nedition.workspace=true\nworkspace='../..'")?;
        assert_eq!(roots["other/pkg/src/lib.rs"].edition, "2021");
        assert!(
            check("[package]\nname='pkg'\nedition.workspace=true\nworkspace='../../..'").is_err()
        );
        Ok(())
    }

    #[test]
    fn resolves_paths_and_uses_target_editions() -> Result<(), DiscoveryError> {
        let roots = targets([
            ("pkg/Cargo.toml", "[package]\nname='app'\nedition='2024'\n[lib]\npath='.././lib.rs'\nedition='2021'\n[[bin]]\nname='renamed'\npath='./src/bin/./app.rs'\nedition='2018'\n[[bin]]\nname='tool'\nedition='2015'\n"),
            ("lib.rs",""), ("pkg/src/bin/app.rs",""), ("pkg/src/bin/tool/main.rs",""),
        ].into_iter())?;
        assert_eq!(roots.len(), 3);
        assert_eq!(roots["lib.rs"].edition, "2021");
        assert_eq!(roots["pkg/src/bin/app.rs"].edition, "2018");
        assert_eq!(roots["pkg/src/bin/tool/main.rs"].edition, "2015");
        Ok(())
    }

    #[test]
    fn explicit_binaries_disable_2015_auto_discovery_unless_overridden()
    -> Result<(), DiscoveryError> {
        for (setting, expected) in [("", 1), ("autobins=true", 2)] {
            let manifest = format!(
                "[package]\nname='app'\n{setting}\n[[bin]]\nname='app'\npath='./src/main.rs'"
            );
            let roots = targets(
                [
                    ("Cargo.toml", manifest.as_str()),
                    ("src/main.rs", ""),
                    ("src/bin/x.rs", ""),
                ]
                .into_iter(),
            )?;
            assert_eq!(roots.len(), expected);
            assert_eq!(roots["src/main.rs"].kind, TargetKind::Binary);
        }
        Ok(())
    }

    #[test]
    fn tracks_auxiliary_owners_and_honors_opt_outs() -> Result<(), DiscoveryError> {
        let files = [
            "build.rs",
            "examples/demo.rs",
            "tests/check/main.rs",
            "benches/run.rs",
            "tool.rs",
        ];
        let discover = |manifest| {
            targets(
                std::iter::once(("Cargo.toml", manifest))
                    .chain(files.into_iter().map(|file| (file, ""))),
            )
        };
        let roots = discover("[package]\nname='app'\nedition='2024'\n")?;
        assert_eq!(roots.len(), 4);
        assert!(
            roots.values().all(|target| matches!(
                target.kind,
                TargetKind::Auxiliary | TargetKind::BuildScript
            ))
        );
        let roots = discover(
            "[package]\nname='app'\nedition='2024'\nbuild=false\nautoexamples=false\nautotests=false\nautobenches=false\n[[example]]\nname='demo'\npath='./tool.rs'",
        )?;
        assert_eq!(roots.len(), 1);
        assert_eq!(roots["tool.rs"].kind, TargetKind::Auxiliary);
        Ok(())
    }

    #[test]
    fn inline_targets_have_the_same_ownership_and_editions() -> Result<(), DiscoveryError> {
        for table in ["bin", "test", "example", "bench"] {
            let inline = format!(
                "{table} = [{{ name='tool', path='./tool.rs', edition='2021' }}]\n[package]\nname='app'"
            );
            let expanded = format!(
                "[package]\nname='app'\n[[{table}]]\nname='tool'\npath='./tool.rs'\nedition='2021'"
            );
            let read = |manifest| targets([("Cargo.toml", manifest), ("tool.rs", "")].into_iter());
            let found = read(&inline)?;
            assert_eq!(found["tool.rs"].edition, "2021");
            assert_eq!(found, read(&expanded)?);
        }
        Ok(())
    }

    #[test]
    fn reports_invalid_inputs_by_kind() {
        for (manifest, expected) in [
            (
                "[package]\nname='app'\n[lib]\npath='../lib.rs'",
                DiscoveryError::OutsideProject("../lib.rs".into()),
            ),
            (
                "[package]\nname='app'\nedition.workspace=true",
                DiscoveryError::Edition("Cargo.toml".into()),
            ),
            (
                "[package]\nname='app'\n[[bin]]\nname='app'\npath='src/./lib.rs'",
                DiscoveryError::AmbiguousTarget("src/lib.rs".into()),
            ),
        ] {
            let err = targets([("Cargo.toml", manifest), ("src/lib.rs", "")].into_iter())
                .expect_err("invalid target");
            assert_eq!(err, expected);
        }
        assert!(matches!(
            targets(
                [(
                    "Cargo.toml",
                    "[package]\nname='app'\n[[bin]]\npath='src/main.rs'"
                )]
                .into_iter()
            ),
            Err(DiscoveryError::Manifest { .. })
        ));
    }
}
