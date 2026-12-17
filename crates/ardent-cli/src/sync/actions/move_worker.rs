//! Trusted worker entry points. Project packages cannot supply a path or arguments.
use super::{
    lsp_session,
    workspace::{self, WorkspaceSnapshot},
};
use ardent_core::structure;
use ardent_execution as execution;
use ardent_format::{MAX_SOURCE_BYTES, MoveEngine, semantic_move::Span};
use ardent_rust_move::{Candidates, Conflict, Engine, Evidence, Site, Snapshot, TraitEvidence};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    io::{self, Read, Write},
    process::Stdio,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, Command},
};

pub(crate) const ARG: &str = "--internal-rust-move";
const MAX_FRAME: usize = 2 * MAX_SOURCE_BYTES;
#[derive(Serialize, Deserialize)]
enum Request {
    Analyze(Snapshot),
    Candidates(Snapshot, Vec<Site>),
    Traits(Snapshot, Vec<Site>),
}

fn frame_size(size: usize) -> io::Result<u32> {
    if size == 0 || size > MAX_FRAME {
        return Err(io::Error::other("Invalid Rust Move worker message size"));
    }
    Ok(size as u32)
}

pub(crate) fn serve() -> io::Result<()> {
    let mut engine = Engine::default();
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    loop {
        let mut size = [0; 4];
        if input.read(&mut size[..1])? == 0 {
            return Ok(());
        }
        input.read_exact(&mut size[1..])?;
        let size = frame_size(u32::from_be_bytes(size) as usize)?;
        let mut bytes = vec![0; size as usize];
        input.read_exact(&mut bytes)?;
        let request = serde_json::from_slice(&bytes)?;
        drop(bytes);
        let reply = match request {
            Request::Analyze(snapshot) => serde_json::to_vec(&engine.analyze(snapshot))?,
            Request::Traits(snapshot, sites) => {
                serde_json::to_vec(&engine.trait_moves(snapshot, &sites))?
            }
            Request::Candidates(snapshot, sites) => {
                serde_json::to_vec(&engine.candidates(snapshot, &sites))?
            }
        };
        output.write_all(&frame_size(reply.len())?.to_be_bytes())?;
        output.write_all(&reply)?;
        output.flush()?;
    }
}

// A package's file patterns must not narrow the verifier's view of a Rust crate.
fn input(
    snapshot: &WorkspaceSnapshot,
    name: &Span,
    active: &dyn Fn() -> bool,
) -> io::Result<Snapshot> {
    let mut files = BTreeMap::new();
    let mut remaining = MAX_SOURCE_BYTES;
    for path in snapshot.files().keys() {
        workspace::check_active(active)?;
        if !path.ends_with(".rs") && path.rsplit('/').next() != Some("Cargo.toml") {
            continue;
        }
        let bytes = snapshot.source(path)?;
        remaining = remaining
            .checked_sub(bytes.len())
            .ok_or_else(|| io::Error::other("Rust Move exceeds the worker input limit"))?;
        files.insert(
            path.clone(),
            String::from_utf8(bytes.into_owned()).map_err(io::Error::other)?,
        );
    }
    Ok(Snapshot {
        files,
        identifier: site(name),
        visibility: Vec::new(),
        changed: Vec::new(),
        related_uses: Default::default(),
        previous: None,
    })
}

fn worker_error(error: io::Error) -> io::Error {
    let kind = error.kind();
    let message = match kind {
        io::ErrorKind::Interrupted => "Rust Move worker request canceled".into(),
        io::ErrorKind::TimedOut => "Rust Move worker timed out".into(),
        _ => format!("Rust Move worker unavailable: {error}"),
    };
    io::Error::new(kind, message)
}

pub(super) struct Review<'a> {
    pub before: &'a WorkspaceSnapshot,
    pub after: &'a WorkspaceSnapshot,
    pub identifier: &'a Span,
    pub destination_owner: Option<&'a Span>,
    pub visibility: &'a [Span],
    pub removed_imports: &'a [Span],
}

#[derive(Default)]
pub(super) struct Worker(Option<Child>);

impl Worker {
    pub(super) fn verify(
        &mut self,
        engine: MoveEngine,
        review: Review<'_>,
        translate: impl Fn(&Span) -> io::Result<Span>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<String> {
        let MoveEngine::Rust = engine;
        let mut before = input(review.before, review.identifier, active)?;
        before.visibility = review.visibility.iter().map(site).collect();
        let changed: Vec<_> = review
            .before
            .files()
            .iter()
            .filter(|(path, hash)| {
                path.ends_with(".rs") && review.after.files().get(*path) != Some(*hash)
            })
            .map(|(path, _)| path.clone())
            .collect();
        before.changed.clone_from(&changed);
        let mut original = self.analyze(before, active)?;
        original.require_complete().map_err(io::Error::other)?;
        let mut next = input(review.after, &translate(review.identifier)?, active)?;
        next.changed = changed;
        next.visibility = review
            .visibility
            .iter()
            .map(|name| translate(name).map(|s| site(&s)))
            .collect::<io::Result<_>>()?;
        let before_digest = structure::content_hash(&serde_json::to_vec(&original)?);
        next.previous = Some(std::mem::take(&mut original.access));
        let projected = self.analyze(next, active)?;
        let expected = review
            .destination_owner
            .map(&translate)
            .transpose()?
            .as_ref()
            .map(site);
        if projected.owner.as_ref().map(|o| &o.self_type) != expected.as_ref() {
            return Err(io::Error::other(
                "Move did not reach the verified implementation",
            ));
        }
        let digest = structure::content_hash(&serde_json::to_vec(&(before_digest, &projected))?);
        original
            .verify(
                projected,
                review.removed_imports.iter().map(site),
                |location| {
                    translate(&Span {
                        file: location.file,
                        start: location.start,
                        end: location.end,
                    })
                    .map(|s| site(&s))
                    .map_err(|error| Conflict::Resolution(error.to_string()))
                },
            )
            .map_err(io::Error::other)?;
        Ok(digest)
    }

    fn analyze(&mut self, snapshot: Snapshot, active: &dyn Fn() -> bool) -> io::Result<Evidence> {
        self.send(Request::Analyze(snapshot), active)
    }

    pub(super) fn candidates(
        &mut self,
        snapshot: &WorkspaceSnapshot,
        identifier: &Span,
        locations: Vec<Site>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Option<Candidates>> {
        let count = locations.len();
        let reply: Option<Candidates> = self.send(
            Request::Candidates(input(snapshot, identifier, active)?, locations),
            active,
        )?;
        workspace::check_active(active)?;
        if reply
            .as_ref()
            .is_some_and(|c| c.destinations.len() != count)
        {
            return Err(io::Error::other("Incomplete Rust Move candidate set"));
        }
        Ok(reply)
    }

    pub(super) fn trait_moves(
        &mut self,
        snapshot: &WorkspaceSnapshot,
        identifier: &Span,
        locations: Vec<Site>,
        visibility: &[Span],
        related_uses: BTreeSet<Site>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<TraitEvidence> {
        let count = locations.len();
        let mut request = input(snapshot, identifier, active)?;
        request.visibility = visibility.iter().map(site).collect();
        request.related_uses = related_uses;
        let reply: TraitEvidence = self.send(Request::Traits(request, locations), active)?;
        if reply.candidates.len() != count {
            return Err(io::Error::other("Incomplete trait destination evidence"));
        }
        Ok(reply)
    }

    fn send<T: DeserializeOwned>(
        &mut self,
        request: Request,
        active: &dyn Fn() -> bool,
    ) -> io::Result<T> {
        let reply = lsp_session::wait(
            self.exchange::<T>(request),
            active,
            Instant::now() + Duration::from_secs(30),
        );
        match reply {
            Ok(result) => result.map_err(io::Error::other),
            Err(error) => {
                self.stop();
                Err(worker_error(error))
            }
        }
    }

    async fn exchange<T: DeserializeOwned>(
        &mut self,
        request: Request,
    ) -> io::Result<Result<T, Conflict>> {
        let request = serde_json::to_vec(&request)?;
        let size = frame_size(request.len())?;
        if self.0.is_none() {
            self.0 = Some(Self::start().await?);
        }
        let child = self
            .0
            .as_mut()
            .ok_or_else(|| io::Error::other("Missing worker"))?;
        let input = child
            .stdin
            .as_mut()
            .ok_or_else(|| io::Error::other("Missing worker input"))?;
        let output = child
            .stdout
            .as_mut()
            .ok_or_else(|| io::Error::other("Missing worker output"))?;
        input.write_u32(size).await?;
        input.write_all(&request).await?;
        input.flush().await?;
        let size = frame_size(output.read_u32().await? as usize)?;
        let mut bytes = vec![0; size as usize];
        output.read_exact(&mut bytes).await?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    async fn start() -> io::Result<Child> {
        let executable = env::current_exe()?;
        let mut command = Command::new(&executable);
        #[cfg(not(test))]
        command.arg(ARG);
        #[cfg(test)]
        command.args([
            "--ignored",
            "--exact",
            "sync::actions::move_worker::run_test_worker",
            "--nocapture",
        ]);
        let child = command
            .current_dir(
                executable
                    .parent()
                    .ok_or_else(|| io::Error::other("Missing Ardent directory"))?,
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        #[cfg(test)]
        let child = skip_test_banner(child).await?;
        Ok(child)
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.start_kill();
            let _ = execution::background(async move {
                let _ = child.wait().await;
            });
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
    }
}

// Unit tests re-execute the test harness instead of the CLI entry point.
#[cfg(test)]
async fn skip_test_banner(mut child: Child) -> io::Result<Child> {
    let stdout = child
        .stdout
        .as_mut()
        .ok_or_else(|| io::Error::other("Missing test output"))?;
    for _ in 0..4096 {
        if stdout.read_u8().await? == 0 {
            return Ok(child);
        }
    }
    Err(io::Error::other("Missing worker test handshake"))
}

#[test]
#[ignore = "worker subprocess entry point"]
fn run_test_worker() -> io::Result<()> {
    io::stdout().write_all(&[0])?;
    io::stdout().flush()?;
    serve()
}

pub(super) fn site(span: &Span) -> Site {
    Site {
        file: span.file.clone(),
        start: span.start,
        end: span.end,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command as Compiler};

    #[test]
    fn timeout_identifies_the_worker() {
        let error = worker_error(io::ErrorKind::TimedOut.into());
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert_eq!(error.to_string(), "Rust Move worker timed out");
    }

    fn snapshot(text: &str) -> Snapshot {
        let start = text.find("moved").expect("fixture name") as u32;
        Snapshot {
            visibility: Vec::new(),
            changed: Vec::new(),
            related_uses: Default::default(),
            previous: Some(Default::default()),
            identifier: Site {
                file: "lib.rs".into(),
                start,
                end: start + 5,
            },
            files: BTreeMap::from([
                (
                    "Cargo.toml".into(),
                    "[package]\nname='app'\nedition='2024'\n[lib]\npath='lib.rs'\n".into(),
                ),
                ("lib.rs".into(), text.into()),
            ]),
        }
    }

    #[test]
    fn checks_one_snapshot_for_a_batch_of_impls() -> io::Result<()> {
        let src = "struct S; struct T; impl S { fn moved(){} } impl T {} impl S {}";
        let sites = src
            .match_indices("{}")
            .skip(1)
            .map(|(i, _)| Site {
                file: "lib.rs".into(),
                start: i as u32 + 1,
                end: i as u32 + 2,
            })
            .collect::<Vec<_>>();
        let mut worker = Worker::default();
        let request = || Request::Candidates(snapshot(src), sites.clone());
        assert!(
            worker
                .send::<Option<Candidates>>(request(), &|| false)
                .is_err()
        );
        let reply = worker.send::<Option<Candidates>>(request(), &|| true)?;
        assert!(matches!(
            reply.expect("inherent owner").destinations.as_slice(),
            [None, Some(_)]
        ));
        let changed = src.replace("impl S {}", "impl T {}");
        let reply = worker
            .send::<Option<Candidates>>(Request::Candidates(snapshot(&changed), sites), &|| true)?;
        assert!(matches!(
            reply.expect("inherent owner").destinations.as_slice(),
            [None, None]
        ));
        Ok(())
    }

    fn compile(text: &str, error: Option<&str>) -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        fs::write(dir.path().join("lib.rs"), text)?;
        let result = Compiler::new("rustc")
            .current_dir(dir.path())
            .args([
                "--crate-type=lib",
                "--edition=2024",
                "--emit=metadata",
                "lib.rs",
            ])
            .output()?;
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_eq!(result.status.success(), error.is_none(), "{stderr}");
        if let Some(expected) = error {
            assert!(stderr.contains(expected), "{stderr}");
        }
        Ok(())
    }

    #[test]
    fn checks_access_even_when_the_implicit_field_is_not_named() -> io::Result<()> {
        let mut worker = Worker::default();
        for (access, diagnostic) in [("", Some("E0451")), ("pub(crate)", None)] {
            let code = format!(
                "mod a {{ pub struct moved {{ pub a:u8, {access} b:u8 }} }} mod b {{ type Alias=crate::a::moved; fn f(x:Alias)->Alias {{ Alias{{a:1,..x}} }} }}"
            );
            compile(&code, diagnostic)?;
            let result = worker.analyze(snapshot(&code), &|| true);
            if diagnostic.is_some() {
                let error = result.expect_err("private b");
                assert!(error.to_string().contains("field b"), "{error}");
            } else {
                result?;
            }
        }
        Ok(())
    }

    #[test]
    fn rejects_a_rebound_dependency_even_when_both_versions_compile() -> io::Result<()> {
        let mut worker = Worker::default();
        let original = "mod a { pub fn help() {} } mod b { pub fn help() {} } mod c { use crate::a::help; fn moved() { help(); } }";
        let projected = original.replace("a::help", "b::help");
        compile(original, None)?;
        compile(&projected, None)?;
        let same = worker.analyze(snapshot(original), &|| true)?;
        same.verify(worker.analyze(snapshot(original), &|| true)?, [], Ok)
            .map_err(io::Error::other)?;
        let original = worker.analyze(snapshot(original), &|| true)?;
        let projected = worker.analyze(snapshot(&projected), &|| true)?;
        let error = original
            .verify(projected, [], Ok)
            .expect_err("rebound call");
        assert!(error.to_string().contains("dependency"), "{error}");
        Ok(())
    }

    #[test]
    fn reuses_a_worker_and_discards_failed_sessions() -> io::Result<()> {
        let mut worker = Worker::default();
        let input = || snapshot("fn moved() {}");
        worker.analyze(input(), &|| true)?;
        let id = worker.0.as_ref().and_then(Child::id).expect("live child");
        worker.analyze(input(), &|| true)?;
        assert_eq!(worker.0.as_ref().and_then(Child::id), Some(id));
        let error = worker.analyze(input(), &|| false).expect_err("cancel");
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        assert_eq!(error.to_string(), "Rust Move worker request canceled");
        assert!(worker.0.is_none());
        worker.analyze(input(), &|| true)?;
        execution::wait(worker.0.as_mut().expect("restarted").kill())??;
        assert!(worker.analyze(input(), &|| true).is_err());
        assert!(worker.0.is_none());
        worker.analyze(input(), &|| true)?;
        Ok(())
    }
}
