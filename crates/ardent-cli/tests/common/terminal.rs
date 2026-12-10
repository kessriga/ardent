use std::path::Path;
use std::process::Command;

#[path = "pty.rs"]
mod pseudo_terminal;
pub use pseudo_terminal::{open_terminal, resize_to};

pub fn ardent_command(binary: impl AsRef<Path>) -> Command {
    pseudo_terminal::detached(crate::common::ardent_command("python3"), binary)
}
