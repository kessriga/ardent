use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::update;
use ardent_core::config::Config;
use ardent_format::{InstalledPackages, Package, PackageKind};

#[derive(Default)]
pub(crate) struct Resolution {
    pub required_by: BTreeMap<String, BTreeSet<String>>,
    pub errors: Vec<String>,
    kinds: BTreeMap<String, PackageKind>,
}

impl Resolution {
    pub(crate) fn resolve<'a>(
        roots: impl IntoIterator<Item = &'a str>,
        mut lookup: impl FnMut(&str) -> Result<Option<Package>, String>,
    ) -> Self {
        let mut result = Self::default();
        for root in roots {
            result.visit(root, None, &mut Vec::new(), &mut lookup);
        }
        result
    }

    fn visit(
        &mut self,
        name: &str,
        expected: Option<PackageKind>,
        path: &mut Vec<String>,
        lookup: &mut impl FnMut(&str) -> Result<Option<Package>, String>,
    ) {
        let chain = || {
            path.iter()
                .map(String::as_str)
                .chain([name])
                .collect::<Vec<_>>()
                .join(" -> ")
        };
        if path.iter().any(|parent| parent == name) || path.len() >= 128 {
            self.errors.push(format!(
                "cyclic or excessive plugin dependencies: {}",
                chain()
            ));
            return;
        }
        if let Some(kind) = self.kinds.get(name) {
            if expected.is_some_and(|e| e != *kind) {
                self.errors
                    .push(format!("{}: conflicting plugin kinds", chain()));
            }
            return;
        }
        let package = match lookup(name) {
            Ok(Some(p)) => p,
            Ok(None) if expected.is_none() => return,
            Ok(None) => {
                self.errors.push(format!(
                    "{}: missing package. Run ardent plugin install {name}",
                    chain()
                ));
                return;
            }
            Err(error) => {
                self.errors.push(format!("{}: {error}", chain()));
                return;
            }
        };
        if let Some(kind) = expected
            && kind != package.kind
        {
            self.errors.push(format!(
                "{}: expected {kind}, found {}",
                chain(),
                package.kind
            ));
            return;
        }
        self.kinds.insert(name.into(), package.kind);
        path.push(name.into());
        for (child, kind) in package.dependencies {
            self.required_by
                .entry(child.clone())
                .or_default()
                .insert(name.into());
            self.visit(&child, Some(kind), path, lookup);
        }
        path.pop();
    }

    pub(crate) fn include(
        &mut self,
        root: &str,
        dir: &Path,
        packages: &InstalledPackages<'_>,
        user: Option<&Path>,
    ) -> Vec<String> {
        let mut namespaces = Vec::new();
        self.visit(root, None, &mut Vec::new(), &mut |name| {
            let package = match update::previous(dir, name).map_err(|e| e.to_string())? {
                Some(path) => Some(Package::read(&path, name).map_err(|e| e.to_string())?),
                None => super::read_selected(packages, user, name, || {
                    packages.selected_package(name).map_err(|e| e.to_string())
                })?,
            };
            if let Some(package) = &package {
                namespaces.extend(package.namespaces.iter().cloned());
            }
            Ok(package)
        });
        namespaces
    }

    pub(crate) fn chain<'a>(&'a self, name: &'a str) -> String {
        let mut path = vec![name];
        let mut current = name;
        while let Some(parent) = self
            .required_by
            .get(current)
            .and_then(|parents| parents.first())
        {
            if path.contains(&parent.as_str()) {
                break;
            }
            path.push(parent);
            current = parent;
        }
        path.reverse();
        path.join(" -> ")
    }

    pub(crate) fn enable(&self, config: &mut Config) {
        for name in self.required_by.keys() {
            match self.kinds.get(name) {
                Some(PackageKind::Format) => {
                    config.formats.entry(name.clone()).or_default();
                }
                Some(PackageKind::View) => {
                    config.views.entry(name.clone()).or_default();
                }
                Some(PackageKind::Value) => {
                    config.value_plugins.entry(name.clone()).or_default();
                }
                None => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_dependencies_cycles_and_bad_packages() {
        let resolve = |roots: Vec<&str>| {
            Resolution::resolve(roots, |name| {
                let dependencies = match name {
                    "a" => vec![("b", PackageKind::Value), ("c", PackageKind::Value)],
                    "b" => vec![("c", PackageKind::Value)],
                    "loop" => vec![("loop", PackageKind::Value)],
                    "bad" => vec![("c", PackageKind::Format), ("missing", PackageKind::Value)],
                    "missing" => return Ok(None),
                    _ => vec![],
                };
                Ok(Some(Package {
                    namespaces: vec![],
                    kind: PackageKind::Value,
                    dependencies: dependencies
                        .into_iter()
                        .map(|(k, v)| (k.into(), v))
                        .collect(),
                    version: "1".into(),
                    files: vec![],
                }))
            })
        };
        let result = resolve(vec!["a"]);
        assert!(result.errors.is_empty());
        assert_eq!(result.required_by["c"].len(), 2);
        assert_eq!(result.chain("b"), "a -> b");
        assert!(resolve(vec!["loop"]).errors[0].contains("loop -> loop"));
        assert_eq!(resolve(vec!["bad"]).errors.len(), 2);
    }
}
