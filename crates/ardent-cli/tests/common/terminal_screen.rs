use std::fs::File;
use std::io::{self, Read};
use std::thread;
use std::time::{Duration, Instant};

use vt100::{Parser, Screen};

/// Ratatui updates only changed cells. Wait for the complete screen expected by the caller.
pub fn wait_until(
    master: &mut File,
    terminal: &mut Parser,
    goal: &str,
    ready: impl Fn(&Screen) -> bool,
) -> io::Result<String> {
    let start = Instant::now();
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        match master.read_to_end(&mut bytes) {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => {}
            Err(err) => return Err(err),
        }
        terminal.process(&bytes);
        let screen = terminal.screen();
        if ready(screen) {
            return Ok(screen.contents());
        }
        if start.elapsed() > Duration::from_secs(15) {
            return Err(io::Error::other(format!(
                "waiting to {goal}, saw:\n{}",
                screen.contents()
            )));
        }
        thread::sleep(Duration::from_millis(15));
    }
}
