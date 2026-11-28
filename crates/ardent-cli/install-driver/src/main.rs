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
    let directory = args
        .next()
        .ok_or_else(|| io::Error::other("missing install directory"))?;
    let lock = open_lock(&Path::new(&directory).join(".ardent-release.lock"))?;
    lock.lock()?;
    // The publishing shell and Cargo retain this descriptor if the original caller is interrupted.
    Err(Command::new("sh")
        .args(args)
        .stdin(Stdio::from(lock))
        .exec())
}
