//! Loads installed format and stored view components, runs them under resource limits, and validates their output.

mod package;
pub mod patterns;
mod runtime;

pub use package::{
    FormatPlugin, FormatSession, InstalledPackages, Package, PluginError, ViewPlugin,
};
pub use runtime::computed::{
    CelEngine, CelError, FactInputs, Formula, FormulaInputs, INPUT_BYTES as CEL_INPUT_BYTES,
};
pub use runtime::view::{Backlink, ViewHost};
pub use runtime::{MAX_SOURCE_BYTES, RuntimeError};

/// Source values and their declaring members for the current outline revision.
#[derive(Debug, Default)]
pub struct SourceRows {
    pub properties: ardent_core::properties::NodeProperties,
    /// Type, visibility and description of each qualified source member.
    pub definitions: std::collections::BTreeMap<String, ardent_core::tags::PropertyDefinition>,
    /// Full declaration key for each populated property row.
    pub declarations: std::collections::BTreeMap<(usize, usize), String>,
    /// Effective declaration keys, including properties without a value.
    pub members: std::collections::BTreeMap<usize, Vec<String>>,
}
