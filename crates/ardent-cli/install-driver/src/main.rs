mod access;

use std::env;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

fn open_lock(path: &Path) -> io::Result<File> {
    match OpenOptions::new()
        .write(true)
        .mode(0o444)
        .create_new(true)
        .open(path)
    {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            if !fs::symlink_metadata(path)?.is_file() {
                return Err(io::Error::other(format!(
                    "{} is not a regular lock file",
                    path.display()
                )));
            }
            File::open(path)
        }
        result => result,
    }
}

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let mode = args
        .next()
        .ok_or_else(|| io::Error::other("missing operation"))?;
    let directory = args
        .next()
        .ok_or_else(|| io::Error::other("missing directory"))?;
    let directory = Path::new(&directory);
    let lock = match mode.to_str() {
        // Serialize installers through both user copies. Only publication blocks release readers.
        Some("install-lock") => File::open(directory)?,
        Some("release-lock") => open_lock(&directory.join(".ardent-release.lock"))?,
        Some("prepare-bin") => {
            if access::prepare_bin(directory)? {
                println!("shared");
            }
            return Ok(());
        }
        Some("publish-tracking") => {
            let stage = args
                .next()
                .ok_or_else(|| io::Error::other("missing Cargo staging directory"))?;
            return access::publish_tracking(Path::new(&stage), directory);
        }
        Some("package-root-access" | "package-access") => {
            let path = args
                .next()
                .ok_or_else(|| io::Error::other("missing package path"))?;
            let policy = fs::metadata(directory)?;
            return if mode == "package-root-access" {
                access::prepare_root(Path::new(&path), &policy)
            } else {
                access::prepare_package(Path::new(&path), &policy)
            };
        }
        _ => return Err(io::Error::other("unknown installer operation")),
    };
    lock.lock()?;
    // The publishing shell and Cargo retain this descriptor if the original caller is interrupted.
    Err(Command::new("sh")
        .args(args)
        .stdin(Stdio::from(lock))
        .exec())
}
