wit_bindgen::generate!({ path: "../../wit", world: "semantic-relocation", pub_export_macro: true });
pub use exports::ardent::format::semantic_move::{
    Document, Fact, Guest, ImportTarget, PathSyntax, Plan, Query, QueryKind, Repair, RepairKind,
    Request, Span,
};
