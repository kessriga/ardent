//! Run with python3 spikes/task-38/measure.py from the TASK-38 checkout.
mod fixtures;
mod semantic;

use std::{env, fs, io, path::Path, time::Instant};

use fixtures::File;
use semantic::{Preview, Session};

fn main() -> io::Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    if let [modules, callers, output] = args.as_slice() {
        return benchmark(
            modules.parse().expect("modules"),
            callers.parse().expect("callers"),
            Path::new(output),
        );
    }
    let [output] = args.as_slice() else {
        return Err(io::Error::other("run python3 spikes/task-38/measure.py"));
    };
    let dir = Path::new(output);
    for case in fixtures::cases() {
        let files = case.files(1, 1);
        let mut session = Session::new(&files);
        let preview = session.preview(&case, &files);
        let repeated = session.preview(&case, &files);
        assert_eq!(preview.changes, repeated.changes);
        assert_eq!(preview.conflicts, repeated.conflicts);
        assert_eq!(preview.callers, repeated.callers);
        export(&dir.join(case.name), &files, &preview)?;
        println!(
            "{}\t{}\t{}",
            case.name,
            preview.callers.len(),
            preview.conflicts.into_iter().collect::<Vec<_>>().join(", ")
        );
    }
    Ok(())
}

fn export(dir: &Path, files: &[File], preview: &Preview) -> io::Result<()> {
    for stage in ["before", "after"] {
        let path = dir.join(stage);
        fs::create_dir_all(dir)?;
        fs::create_dir(&path)?;
        for (i, file) in files.iter().enumerate() {
            let text = if stage == "after" {
                preview.changes.get(&i).unwrap_or(&file.text)
            } else {
                &file.text
            };
            fs::write(path.join(&file.path), text)?;
        }
    }
    Ok(())
}

fn benchmark(modules: usize, callers: usize, output: &Path) -> io::Result<()> {
    let case = fixtures::cases()
        .into_iter()
        .find(|c| c.name == "repaired_shadow")
        .expect("benchmark fixture");
    let files = case.files(modules, callers);
    let start = Instant::now();
    let mut session = Session::new(&files);
    let first = session.preview(&case, &files);
    let cold = start.elapsed();
    assert_eq!(first.callers.len(), callers);
    assert!(first.conflicts.is_empty(), "{:?}", first.conflicts);
    let mut warm = Vec::new();
    for _ in 0..50 {
        let start = Instant::now();
        let p = session.preview(&case, &files);
        warm.push(start.elapsed());
        assert_eq!(p.changes, first.changes);
        assert_eq!(p.callers, first.callers);
        assert_eq!(p.conflicts, first.conflicts);
    }
    warm.sort();
    println!(
        "{} files, callers={callers}, cold {:.2?}, warm median {:.2?}, p95 {:.2?}",
        files.len(),
        cold,
        warm[24],
        warm[47]
    );
    export(output, &files, &first)
}
