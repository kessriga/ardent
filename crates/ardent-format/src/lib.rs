//! Loads installed format and stored view components, runs them under resource limits, and validates their output.

use std::ops::Range;

mod package;
pub mod patterns;
mod runtime;

pub use package::{
    FormatPlugin, FormatSession, InstalledPackages, LanguageCommand, LanguageServer, MoveEngine,
    Package, PackageKind, PluginError, ViewPlugin, ViewTags, bundled_rust_server,
};
pub use runtime::computed::{
    Atom as CelAtom, CelEngine, CelError, CelInput, CelMaps, CelScope,
    Declaration as CelDeclaration, DeclaredType as CelType, EntityKind as CelEntityKind, Formula,
    INPUT_BYTES as CEL_INPUT_BYTES, MapKind as CelMapKind, MapRequest as CelMapRequest,
    ScalarType as FunctionResult, Signature as FunctionSignature, Usage as CelUsage,
};
pub use runtime::node_functions::NodeFunctions;
pub use runtime::relocation::{Boundary as ReceivingBoundary, Selection as Relocation};
pub use runtime::value::{ValueCommand, ValuePlugin, ValuePlugins};
pub use runtime::view::{Backlink, ViewHost};
pub use runtime::{MAX_SOURCE_BYTES, RuntimeError};
pub use runtime::{move_parameters, related_moves, semantic_move};

/// The syntax change needed when a rename expands or contracts a record shorthand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenameAdjustment {
    InsertField(usize),
    InsertValue(usize),
    Remove(Range<usize>),
}

/// Source ranges approved by the format for one sibling permutation.
#[derive(Debug)]
pub struct SiblingPayloads {
    pub ranges: Vec<Range<usize>>,
    /// Source-adjacent gap fragments, expressed as offsets within that gap.
    pub separator: Option<Vec<Range<usize>>>,
}

/// A format's verified removal range and the editable value it contains.
pub struct PropertyUnset {
    pub removal: Range<usize>,
    pub value: Range<usize>,
}

/// Editor values and source spelling of a writable system.node.content property.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentEdit {
    pub range: Range<usize>,
    pub initial: String,
    pub multiline: bool,
}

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

#[derive(Debug, Default)]
pub struct CreationOffers {
    /// Valid creation choices in component order.
    pub signatures: Vec<ardent_core::actions::CreateSignature>,
    /// Unavailable choices, keyed by their qualified child type.
    pub rejected: std::collections::BTreeMap<String, String>,
}
