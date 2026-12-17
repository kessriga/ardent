//! Construct a local crate graph without running Cargo, build scripts or macros.
use crate::Conflict;
use ardent_rust_project::{self as cargo, TargetKind};
use hir::{CfgOptions, Semantics, sym};
use ide_db::{
    ChangeWithProcMacros, FileId, RootDatabase,
    base_db::{
        AbsPathBuf, CrateBuilderId, CrateGraphBuilder, CrateName, CrateOrigin, CrateWorkspaceData,
        DependencyBuilder, FileSet, SourceRoot, VfsPath,
    },
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, env};

type Files = BTreeMap<String, String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(super) enum Build {
    Normal,
    Test,
}

impl Build {
    pub const ALL: [Self; 2] = [Self::Normal, Self::Test];

    // Each reviewed file has a distinct identity in the ordinary and test source roots.
    fn file(self, index: usize) -> FileId {
        FileId::from_raw(index as u32 * 2 + self as u32)
    }

    pub fn of(file: FileId) -> Self {
        Self::ALL[file.index() as usize % 2]
    }
}

pub(super) struct Project {
    pub db: RootDatabase,
    paths: Vec<String>,
    files: Files,
    pub targets: BTreeMap<String, cargo::Target>,
}

impl Project {
    pub fn matches(&self, files: &Files) -> bool {
        self.files.keys().eq(files.keys())
            && self
                .files
                .iter()
                .all(|(path, text)| path.ends_with(".rs") || files.get(path) == Some(text))
    }

    pub fn path(&self, id: FileId) -> Result<&str, String> {
        self.paths
            .get(id.index() as usize / 2)
            .map(String::as_str)
            .ok_or("Unknown Rust source".into())
    }

    pub fn text(&self, file: FileId) -> Result<&str, String> {
        self.files
            .get(self.path(file)?)
            .map(String::as_str)
            .ok_or("Missing Rust source".into())
    }

    pub fn id(&self, path: &str, build: Build) -> Result<FileId, String> {
        self.paths
            .binary_search_by(|name| name.as_str().cmp(path))
            .map(|i| build.file(i))
            .map_err(|_| format!("Unknown Rust source {path}"))
    }

    pub fn update(&mut self, files: Files) {
        let mut change = ChangeWithProcMacros::default();
        for (i, path) in self.paths.iter().enumerate() {
            if let Some(text) = files.get(path)
                && self.files.get(path) != Some(text)
            {
                for build in Build::ALL {
                    change.change_file(build.file(i), Some(text.clone()));
                }
            }
        }
        change.apply(&mut self.db);
        self.files = files;
    }

    pub fn load(files: &Files) -> Result<Self, Conflict> {
        let paths: Vec<_> = files
            .keys()
            .filter(|p| p.ends_with(".rs"))
            .cloned()
            .collect();
        let roots = Build::ALL
            .into_iter()
            .map(|build| {
                let mut source = FileSet::default();
                for (i, path) in paths.iter().enumerate() {
                    source.insert(build.file(i), VfsPath::new_virtual_path(format!("/{path}")));
                }
                SourceRoot::new_local(source)
            })
            .collect();
        let targets = cargo::targets(
            files
                .iter()
                .map(|(path, text)| (path.as_str(), text.as_str())),
        )
        .map_err(Conflict::Discovery)?;
        let mut project = Self {
            db: RootDatabase::default(),
            paths,
            files: Files::new(),
            targets,
        };
        let mut change = ChangeWithProcMacros::default();
        change.set_roots(roots);
        change.set_crate_graph(project.crate_graph()?);
        change.apply(&mut project.db);
        Ok(project)
    }

    fn crate_graph(&self) -> Result<CrateGraphBuilder, Conflict> {
        let cwd = worker_directory()?;
        let mut graph = CrateGraphBuilder::default();
        let mut ids = BTreeMap::new();
        for (file, target) in &self.targets {
            for build in Build::ALL {
                if build == Build::Test && target.kind == TargetKind::BuildScript {
                    continue;
                }
                let id = self.register(&mut graph, &cwd, file, target, build)?;
                ids.insert((file, build), id);
            }
        }
        // Cargo links even a unit test to ordinary builds of its dependencies.
        for ((file, build), id) in &ids {
            let target = &self.targets[*file];
            let dev = target
                .dev_dependencies
                .iter()
                .filter(|_| *build == Build::Test);
            for (name, library) in target.dependencies.iter().chain(dev) {
                let &dependency = ids
                    .get(&(library, Build::Normal))
                    .ok_or_else(|| Conflict::Project(format!("Missing Rust target {library}")))?;
                graph
                    .add_dep(
                        *id,
                        DependencyBuilder::new(CrateName::normalize_dashes(name), dependency),
                    )
                    .map_err(|_| {
                        Conflict::Project(format!(
                            "Cyclic Rust dependency from {file} to {library}"
                        ))
                    })?;
            }
        }
        Ok(graph)
    }

    fn register(
        &self,
        graph: &mut CrateGraphBuilder,
        cwd: &AbsPathBuf,
        file: &str,
        target: &cargo::Target,
        build: Build,
    ) -> Result<CrateBuilderId, Conflict> {
        let edition = target
            .edition
            .parse()
            .map_err(|_| Conflict::Project(format!("Unknown Rust edition for {file}")))?;
        let id = self.id(file, build).map_err(Conflict::Project)?;
        let mut cfg = CfgOptions::default();
        if build == Build::Test {
            cfg.insert_atom(sym::test);
        }
        Ok(graph.add_crate_root(
            id,
            edition,
            None,
            None,
            cfg,
            None,
            Default::default(),
            CrateOrigin::Local {
                repo: None,
                name: None,
            },
            Vec::new(),
            false,
            cwd.clone().into(),
            CrateWorkspaceData {
                target: Err("No target layout for source analysis".into()),
                toolchain: None,
            }
            .into(),
        ))
    }
    pub fn root(&self, sema: &Semantics<'_, RootDatabase>, file: FileId) -> Result<FileId, String> {
        let mut owners = sema.file_to_module_defs(file);
        let owner = owners
            .next()
            .ok_or("Rust source is outside the crate graph")?;
        if owners.next().is_some() {
            return Err("Ambiguous Rust crate ownership".into());
        }
        let root = owner.krate(&self.db).root_file(&self.db);
        if matches!(
            self.targets[self.path(root)?].kind,
            TargetKind::Auxiliary | TargetKind::BuildScript
        ) {
            return Err("Move requires a library or binary target".into());
        }
        Ok(root)
    }
}

fn worker_directory() -> Result<AbsPathBuf, Conflict> {
    let cwd = env::current_dir().map_err(|e| Conflict::Project(e.to_string()))?;
    AbsPathBuf::try_from(
        cwd.to_str()
            .ok_or_else(|| Conflict::Project("Non-UTF-8 worker directory".into()))?,
    )
    .map_err(|_| Conflict::Project("Invalid worker directory".into()))
}
