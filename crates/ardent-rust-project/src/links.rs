//! Resolve local Cargo dependencies without executing metadata or fetching crates.
use crate::{self as cargo, DiscoveryError, Manifests, Roots, TargetKind};
use std::collections::BTreeMap;
use toml_edit::Item;

pub(super) fn connect(
    manifests: &Manifests<'_>,
    targets: &mut Roots,
) -> Result<(), DiscoveryError> {
    let libraries = libraries(manifests, targets);
    for target in targets.values_mut() {
        let dir = target.package_dir.as_str();
        let Some(manifest) = manifests.get(dir) else {
            continue;
        };
        let Some(package) = manifest.get("package") else {
            continue;
        };
        let inherited = cargo::workspace(manifests, dir, package)?;
        let workspace = inherited.map_or(dir, |(root, _)| root);
        let patches = manifests.get(workspace).and_then(|m| m.get("patch"));
        let links = &mut target.dependencies;
        if matches!(target.kind, TargetKind::Binary | TargetKind::Auxiliary)
            && let Some((name, path)) = libraries.get(dir.trim_end_matches('/'))
        {
            links.insert((*name).into(), path.clone());
        }
        for (section, alias, entry) in entries(manifest.as_item(), target.kind) {
            let missing = || DiscoveryError::MissingDependency {
                file: format!("{dir}Cargo.toml"),
                name: alias.into(),
            };
            let (base, spec) = dependency(dir, entry, alias, inherited).ok_or_else(missing)?;
            let package = spec.get("package").and_then(Item::as_str).unwrap_or(alias);
            let root = if let Some(path) = spec.get("path").and_then(Item::as_str) {
                cargo::resolve(base, path)?
            } else if let Some(root) = patched(workspace, patches, package)? {
                root
            } else {
                target.external.insert(alias.replace('-', "_"));
                continue;
            };
            let (name, file) = libraries.get(&root).ok_or_else(missing)?;
            let import = if spec.get("package").is_some() {
                alias
            } else {
                *name
            };
            let links = if section == "dev-dependencies" && target.kind != TargetKind::Auxiliary {
                &mut target.dev_dependencies
            } else {
                &mut target.dependencies
            };
            if let Some(old) = links.insert(import.into(), file.clone())
                && old != *file
            {
                return Err(DiscoveryError::AmbiguousTarget(format!("{dir}{import}")));
            }
        }
    }
    Ok(())
}

// A local patch may satisfy a version dependency. Never drop that potential consumer.
fn patched(
    base: &str,
    patches: Option<&Item>,
    package: &str,
) -> Result<Option<String>, DiscoveryError> {
    let mut found = None;
    for (alias, patch) in patches
        .and_then(Item::as_table_like)
        .into_iter()
        .flat_map(|sources| sources.iter())
        .filter_map(|(_, source)| source.as_table_like())
        .flat_map(|patches| patches.iter())
    {
        if patch.get("package").and_then(Item::as_str).unwrap_or(alias) == package
            && let Some(path) = patch.get("path").and_then(Item::as_str)
        {
            let root = cargo::resolve(base, path)?;
            if found.as_ref().is_some_and(|old| old != &root) {
                return Err(DiscoveryError::AmbiguousTarget(package.into()));
            }
            found = Some(root);
        }
    }
    Ok(found)
}

fn libraries<'a>(
    manifests: &'a Manifests<'_>,
    targets: &Roots,
) -> BTreeMap<String, (&'a str, String)> {
    let mut libraries = BTreeMap::new();
    for (path, target) in targets
        .iter()
        .filter(|(_, t)| t.kind == TargetKind::Library)
    {
        let dir = target.package_dir.as_str();
        let Some(manifest) = manifests.get(dir) else {
            continue;
        };
        let name = manifest
            .get("lib")
            .and_then(|lib| lib.get("name"))
            .or_else(|| manifest.get("package")?.get("name"))
            .and_then(Item::as_str);
        if let Some(name) = name {
            libraries.insert(dir.trim_end_matches('/').to_owned(), (name, path.clone()));
        }
    }
    libraries
}

fn entries(manifest: &Item, kind: TargetKind) -> impl Iterator<Item = (&str, &str, &Item)> {
    let conditional = manifest
        .get("target")
        .and_then(Item::as_table_like)
        .into_iter()
        .flat_map(|t| t.iter().map(|(_, item)| item));
    std::iter::once(manifest)
        .chain(conditional)
        .flat_map(move |table| {
            sections(kind)
                .iter()
                .filter_map(move |&section| Some((section, table.get(section)?.as_table_like()?)))
                .flat_map(|(section, deps)| {
                    deps.iter()
                        .map(move |(alias, entry)| (section, alias, entry))
                })
        })
}

fn sections(kind: TargetKind) -> &'static [&'static str] {
    match kind {
        TargetKind::BuildScript => &["build-dependencies"],
        TargetKind::Library | TargetKind::Binary | TargetKind::Auxiliary => {
            &["dependencies", "dev-dependencies"]
        }
    }
}

fn dependency<'a>(
    dir: &'a str,
    entry: &'a Item,
    alias: &str,
    inherited: Option<(&'a str, &'a Item)>,
) -> Option<(&'a str, &'a Item)> {
    if entry.get("workspace").and_then(Item::as_bool) != Some(true) {
        return Some((dir, entry));
    }
    let (root, workspace) = inherited?;
    Some((root, workspace.get("dependencies")?.get(alias)?))
}

#[cfg(test)]
mod tests {
    use crate::{self as cargo, DiscoveryError};

    #[test]
    fn connects_same_package_and_local_libraries_by_import_name() -> Result<(), DiscoveryError> {
        let targets = cargo::targets(
            [
                (
                    "Cargo.toml",
                    "[workspace.dependencies]\nrenamed={package='engine',path='engine'}",
                ),
                (
                    "engine/Cargo.toml",
                    "[package]\nname='engine'\n[lib]\nname='custom'",
                ),
                ("engine/src/lib.rs", ""),
                ("engine/src/main.rs", ""),
                ("engine/build.rs", ""),
                (
                    "client/Cargo.toml",
                    "[package]\nname='client'\n[dependencies]\nrenamed.workspace=true",
                ),
                ("client/src/lib.rs", ""),
                (
                    "tests/Cargo.toml",
                    "[package]\nname='tests'\n[dev-dependencies]\nengine={path='../engine'}",
                ),
                ("tests/tests/check.rs", ""),
                ("tests/src/lib.rs", ""),
                ("tests/src/main.rs", ""),
            ]
            .into_iter(),
        )?;
        for (root, name) in [
            ("engine/src/main.rs", "custom"),
            ("client/src/lib.rs", "renamed"),
            ("tests/tests/check.rs", "custom"),
        ] {
            assert_eq!(targets[root].dependencies[name], "engine/src/lib.rs");
        }
        for root in ["tests/src/lib.rs", "tests/src/main.rs"] {
            assert!(!targets[root].dependencies.contains_key("custom"));
            assert_eq!(
                targets[root].dev_dependencies["custom"],
                "engine/src/lib.rs"
            );
        }
        assert!(targets["engine/build.rs"].dependencies.is_empty());
        Ok(())
    }
}
