use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Output};

use ardent_core::layout;
use ignore::gitignore::GitignoreBuilder;

use super::{RECORD, optional_read};
use crate::sync::source_insertion::Target;
use crate::tracked;

const RULES: &str = ".gitignore";

pub(super) fn ensure(root: &Path, metadata: &Path, staging: &Path) -> io::Result<()> {
    let metadata_root = root.canonicalize()?.join(layout::ARDENT_DIR);
    let in_git = tracked::git_root(&metadata_root).is_some();
    let record = Path::new(RECORD);
    for path in [record, Path::new(layout::WORKSPACE_MOVES_DIR)]
        .into_iter()
        .filter(|_| in_git)
    {
        let index = git(&metadata_root, &["ls-files", "--cached", "--"], path)?;
        if !index.status.success() {
            return Err(git_error(&index));
        }
        if !index.stdout.is_empty() {
            return Err(io::Error::other(format!(
                "{} is already in the Git index. Remove it from the index before approving a workspace edit.",
                path.display()
            )));
        }
    }

    match optional_read(metadata, Path::new(RULES), ardent_format::MAX_SOURCE_BYTES)? {
        Some(original) => {
            if let Some(updated) = with_exclusions(&original)? {
                let target = Target::open(metadata, Path::new(RULES), &original)?;
                target
                    .stage_in(&updated, staging)?
                    .publish_checked(&target, &original, || Ok(()))?;
                target.sync_parent()?;
            }
        }
        None => {
            let mut file = layout::shared_temp_file(staging)?;
            file.write_all(layout::PROJECT_GITIGNORE)?;
            file.as_file().sync_all()?;
            file.persist_noclobber(metadata.join(RULES))
                .map_err(|e| e.error)?;
            layout::sync_dir(metadata)?;
        }
    }
    if in_git {
        for path in [
            record,
            Path::new("cache/tmp/"),
            Path::new(".workspace-moves/"),
        ] {
            let ignored = git(&metadata_root, &["check-ignore", "-q", "--"], path)?;
            if !ignored.status.success() {
                if ignored.status.code() != Some(1) {
                    return Err(git_error(&ignored));
                }
                return Err(io::Error::other(format!(
                    "Git must ignore {} before storing a workspace approval",
                    path.display()
                )));
            }
        }
    }
    Ok(())
}

fn with_exclusions(original: &[u8]) -> io::Result<Option<Vec<u8>>> {
    let mut rules = GitignoreBuilder::new(".");
    for line in original.split(|byte| *byte == b'\n') {
        if let Ok(line) = std::str::from_utf8(line) {
            // Git skips malformed patterns. Keep their authored bytes when adding the exclusions.
            let _ = rules.add_line(None, line.trim_end_matches('\r'));
        }
    }
    let rules = rules.build().map_err(io::Error::other)?;
    let mut updated = original.to_vec();
    let newline: &[u8] = if original.windows(2).any(|s| s == b"\r\n") {
        b"\r\n"
    } else {
        b"\n"
    };
    for (path, directory) in [
        ("cache/tmp", true),
        (RECORD, false),
        (layout::WORKSPACE_MOVES_DIR, true),
    ] {
        if rules
            .matched_path_or_any_parents(path, directory)
            .is_ignore()
        {
            continue;
        }
        if !updated.is_empty() && !updated.ends_with(b"\n") {
            updated.extend_from_slice(newline);
        }
        updated.push(b'/');
        updated.extend_from_slice(path.as_bytes());
        if directory {
            updated.push(b'/');
        }
        updated.extend_from_slice(newline);
    }
    Ok((updated.len() != original.len()).then_some(updated))
}

fn git(root: &Path, args: &[&str], relative: &Path) -> io::Result<Output> {
    Command::new("git")
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .arg(relative)
        .output()
        .map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("Could not verify workspace approval Git exclusions: {error}"),
            )
        })
}

fn git_error(output: &Output) -> io::Error {
    io::Error::other(format!(
        "Could not verify workspace approval Git exclusions: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    ))
}
