//! Share the current, verified format instances between a project's workers.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::{FormatPlugin, SharedScanner};

/// Prepared scanners for one open project or command. Each guest call has exclusive use of its store.
#[derive(Default)]
pub struct FormatSession {
    current: Mutex<BTreeMap<Revision, SharedScanner>>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Revision {
    verification_record: String,
    cache_dir: Option<PathBuf>,
}

impl FormatSession {
    /// Attach freshly verified packages to their live scanners and release removed or changed packages.
    pub fn retain_verified(&self, formats: &mut [FormatPlugin], cache_dir: Option<&Path>) {
        let mut current = self
            .current
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let mut next = BTreeMap::new();
        for format in formats {
            let revision = Revision {
                verification_record: format.verification_record.clone(),
                cache_dir: cache_dir.map(Path::to_owned),
            };
            if let Some(scanner) = current.remove(&revision) {
                format.scanner = scanner;
            }
            next.insert(revision, Arc::clone(&format.scanner));
        }
        *current = next;
    }
}
