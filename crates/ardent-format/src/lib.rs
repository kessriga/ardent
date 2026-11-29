//! Loads installed format and stored view components, runs them under resource limits, and validates their output.

mod package;
pub mod patterns;
mod runtime;

pub use package::{FormatPlugin, InstalledPackages, Package, PluginError, ViewPlugin};
pub use runtime::view::{Backlink, ViewHost};
pub use runtime::{MAX_SOURCE_BYTES, RuntimeError};
