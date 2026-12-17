//! The Rust format component.

#![cfg(any(test, target_arch = "wasm32"))]

use ardent_format_guest::{self as guest, PluginError, QueryEngine};
use guest::scanner::{Guest, Metadata, Node, ScanError};

mod actions;
mod annotations;
mod content_edits;
mod creation_drafts;
mod deletion;
mod functions;
mod highlight;
mod move_parameters;
mod parameters;
mod placement;
mod placement_discovery;
mod properties;
mod property_actions;
mod property_unsets;
mod related_moves;
mod relocation;
mod rename_bindings;
mod rename_shorthands;
mod semantic_move;
mod tags;

struct Component;

fn plugin() -> Result<QueryEngine, PluginError> {
    QueryEngine::new(
        tree_sitter_rust::LANGUAGE.into(),
        include_str!("outline.scm"),
    )
    .map(|engine| {
        engine
            .with_leading_syntax(annotations::leading)
            .with_declared_children(functions::child_positions)
    })
}

thread_local! {
    static ENGINE: Result<QueryEngine, PluginError> = plugin();
}

impl guest::query::Guest for Component {
    fn prepare() {
        ENGINE.with(|_| ());
    }
}

impl guest::highlighting::Guest for Component {
    fn highlight(source: Vec<u8>) -> Vec<guest::highlighting::Span> {
        highlight::spans(&source)
    }
}

impl guest::properties::Guest for Component {
    fn properties(source: Vec<u8>) -> Vec<guest::properties::Group> {
        ENGINE.with(|engine| {
            engine
                .as_ref()
                .ok()
                .and_then(|engine| engine.properties(&source, properties::read).ok())
                .unwrap_or_default()
        })
    }
}

impl Guest for Component {
    fn describe() -> Metadata {
        guest::metadata("rust", env!("CARGO_PKG_VERSION"), &["*.rs"])
    }

    fn scan(source: Vec<u8>) -> Result<Vec<Node>, ScanError> {
        ENGINE.with(|engine| guest::scan(engine.as_ref(), &source))
    }
}

#[cfg(target_arch = "wasm32")]
guest::export!(Component with_types_in guest);
#[cfg(target_arch = "wasm32")]
guest::query::export!(Component with_types_in guest::query);
#[cfg(target_arch = "wasm32")]
guest::highlighting::export!(Component with_types_in guest::highlighting);
#[cfg(target_arch = "wasm32")]
guest::properties::export!(Component with_types_in guest::properties);
#[cfg(target_arch = "wasm32")]
guest::tags::export!(Component with_types_in guest::tags);
guest::tag_descriptions::export!(Component with_types_in guest::tag_descriptions);
#[cfg(target_arch = "wasm32")]
guest::tag_layouts::export!(Component with_types_in guest::tag_layouts);
#[cfg(target_arch = "wasm32")]
guest::tag_child_types::export!(Component with_types_in guest::tag_child_types);
#[cfg(target_arch = "wasm32")]
guest::primary_property_edits::export!(Component with_types_in guest::primary_property_edits);
#[cfg(target_arch = "wasm32")]
guest::content_edits::export!(Component with_types_in guest::content_edits);
#[cfg(target_arch = "wasm32")]
guest::actions::export!(Component with_types_in guest::actions);
#[cfg(target_arch = "wasm32")]
guest::creation_arguments::export!(Component with_types_in guest::creation_arguments);
#[cfg(target_arch = "wasm32")]
guest::creation_drafts::export!(Component with_types_in guest::creation_drafts);
#[cfg(target_arch = "wasm32")]
guest::boolean_markers::export!(Component with_types_in guest::boolean_markers);
#[cfg(target_arch = "wasm32")]
guest::property_actions::export!(Component with_types_in guest::property_actions);
#[cfg(target_arch = "wasm32")]
guest::property_unsets::export!(Component with_types_in guest::property_unsets);
#[cfg(target_arch = "wasm32")]
guest::rename_bindings::export!(Component with_types_in guest::rename_bindings);
#[cfg(target_arch = "wasm32")]
guest::rename_shorthands::export!(Component with_types_in guest::rename_shorthands);
#[cfg(target_arch = "wasm32")]
guest::editable_properties::export!(Component with_types_in guest::editable_properties);

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::ops::Range;

    use ardent_core::outline::{Node, Outline};

    use super::*;

    type TestResult = Result<(), Box<dyn Error>>;

    fn outline(source_path: &str, text: &str) -> Result<Outline, Box<dyn Error>> {
        let top_level = plugin()?.scan(text.as_bytes())?;
        Ok(Outline::build(
            "rust",
            source_path,
            text.as_bytes(),
            &top_level,
        ))
    }

    fn paths(source_path: &str, text: &str) -> Result<Vec<String>, Box<dyn Error>> {
        Ok(outline(source_path, text)?
            .nodes
            .into_iter()
            .map(|node| node.path)
            .collect())
    }

    fn node<'a>(outline: &'a Outline, path: &str) -> Option<&'a Node> {
        outline.nodes.iter().find(|node| node.path == path)
    }

    fn range(source_path: &str, text: &str, path: &str) -> Result<Range<usize>, Box<dyn Error>> {
        let outline = outline(source_path, text)?;
        let node = node(&outline, path).ok_or_else(|| format!("no node {path}"))?;
        Ok(node.range.clone())
    }

    /// The byte offset of `part` in `text`.
    fn offset(text: &str, part: &str) -> Result<usize, Box<dyn Error>> {
        Ok(text.find(part).ok_or_else(|| format!("no {part:?}"))?)
    }

    #[test]
    fn identity() -> TestResult {
        let meta = Component::describe();
        assert_eq!(
            (meta.name.as_str(), meta.version.as_str()),
            ("rust", "0.1.0")
        );
        assert_eq!(meta.files, ["*.rs"]);
        assert!(meta.prefixes.is_empty());
        Ok(())
    }

    const ENGINE: &str = "pub struct Engine {\n    files: Vec<String>,\n}\n\nimpl Engine {\n    pub fn run(&self) -> \
                          usize {\n        self.files.len()\n    }\n\n    fn reset(&mut self) {\n        \
                          self.files.clear();\n    }\n}\n";

    #[test]
    fn structure_of_the_spec_example() -> TestResult {
        let outline = outline("src/engine.rs", ENGINE)?;
        let rows: Vec<String> = outline
            .nodes
            .iter()
            .map(|n| {
                format!(
                    "{} | {} | {}..{} | {}",
                    n.path, n.kind, n.range.start, n.range.end, n.fingerprint
                )
            })
            .collect();
        assert_eq!(ENGINE.len(), 188);
        assert_eq!(rows.len(), 16, "{rows:#?}");
        for row in [
            "src/engine.rs | file | 0..188 | 174add0298423e83",
            "src/engine.rs#impl Engine | impl | 47..187 | e756306dadb3fb00",
            "src/engine.rs#impl Engine/fn run | fn | 65..124 | a33b27c3382d2785",
            "src/engine.rs#impl Engine/fn reset | fn | 130..185 | 0c3892e426b726a6",
        ] {
            assert!(rows.iter().any(|r| r == row), "{row}\n{rows:#?}");
        }
        assert_eq!(
            node(&outline, "src/engine.rs#struct Engine").map(|n| n.kind.as_str()),
            Some("struct")
        );
        assert_eq!(
            node(&outline, "src/engine.rs#struct Engine/files").map(|n| n.kind.as_str()),
            Some("field")
        );
        Ok(())
    }

    #[test]
    fn signature_children_have_their_written_ranges_and_types() -> TestResult {
        use guest::properties::Guest as _;

        let text = "trait Example { fn find<'a, 'b: 'a, T: Read + Send, const N: usize>(self: Box<Self>, key: &'a T, cb: fn(i32) -> i32) -> Option<T>; fn reset(&mut self); fn unit() -> (); }";
        let outline = outline("a.rs", text)?;
        let groups = Component::properties(text.as_bytes().to_vec());
        let mut rows = Vec::new();
        let mut functions = Vec::new();
        for (index, node) in outline.nodes.iter().skip(1).enumerate() {
            let values = groups
                .iter()
                .find(|g| g.node as usize == index)
                .into_iter()
                .flat_map(|g| &g.properties)
                .map(|p| (p.name.as_str(), p.value.as_str(), p.inline))
                .collect::<Vec<_>>();
            assert_ne!(node.kind, "return");
            if node.kind == "fn" {
                functions.push((node.label.as_str(), values));
            } else if matches!(node.kind.as_str(), "generic" | "parameter") {
                rows.push((node.label.as_str(), &text[node.range.clone()], values));
            }
        }
        assert_eq!(
            functions,
            [
                ("fn find", vec![("return-type", "Option<T>", true)]),
                ("fn reset", vec![]),
                ("fn unit", vec![("return-type", "()", true)]),
            ]
        );
        assert_eq!(
            rows,
            [
                ("'a", "'a", vec![]),
                ("'b", "'b: 'a", vec![("bound", "'a", true)]),
                ("T", "T: Read + Send", vec![("bound", "Read + Send", true)]),
                (
                    "N",
                    "const N: usize",
                    vec![("declared-type", "usize", true)]
                ),
                (
                    "self",
                    "self: Box<Self>",
                    vec![
                        ("declared-type", "Box<Self>", true),
                        ("receiver-form", "self: Box<Self>", true)
                    ]
                ),
                (
                    "key",
                    "key: &'a T",
                    vec![
                        ("declared-type", "&'a T", true),
                        ("binding-mutable", "false", true)
                    ]
                ),
                (
                    "cb",
                    "cb: fn(i32) -> i32",
                    vec![
                        ("declared-type", "fn(i32) -> i32", true),
                        ("binding-mutable", "false", true)
                    ]
                ),
                (
                    "self",
                    "&mut self",
                    vec![("receiver-form", "&mut self", true)]
                ),
            ]
        );
        Ok(())
    }

    #[test]
    fn signature_previews_preserve_attributes_patterns_and_variadics() -> TestResult {
        let text = "extern \"C\" { fn call<#[a] T>(_: u8, #[b] (a, b): (u8, u8), args: ...); }";
        let outline = outline("a.rs", text)?;
        let declarations: Vec<_> = outline
            .nodes
            .iter()
            .filter(|node| matches!(node.kind.as_str(), "generic" | "parameter"))
            .map(|node| (node.label.as_str(), &text[node.range.clone()]))
            .collect();
        assert_eq!(
            declarations,
            [
                ("T", "#[a] T"),
                ("_", "_: u8"),
                ("(a, b)", "#[b] (a, b): (u8, u8)"),
                ("args", "args: ..."),
            ]
        );
        Ok(())
    }

    #[test]
    fn comments_between_signature_attributes_and_parameters_stay_in_the_preview() -> TestResult {
        let text = "trait X { fn f<#[a] /* why */ #[b] // detail\n T, U>(#[cfg(unix)] /* platform */ x: T, y: U, #[c] // unnamed\n u8); }";
        let outline = outline("a.rs", text)?;
        let previews: Vec<_> = outline
            .nodes
            .iter()
            .filter(|node| matches!(node.kind.as_str(), "generic" | "parameter"))
            .map(|node| &text[node.range.clone()])
            .collect();
        assert_eq!(
            previews,
            [
                "#[a] /* why */ #[b] // detail\n T",
                "U",
                "#[cfg(unix)] /* platform */ x: T",
                "y: U",
                "#[c] // unnamed\n u8",
            ]
        );
        Ok(())
    }

    #[test]
    fn signature_attributes_stop_at_the_parameter_separator() -> TestResult {
        let text = "trait X { fn f(#[cfg(any())] _, x: i32, #[cfg(any())] /* first */ _, /* next */ u8); }";
        let outline = outline("a.rs", text)?;
        let inputs: Vec<_> = outline
            .nodes
            .iter()
            .filter(|n| n.kind == "parameter")
            .map(|n| (n.path.as_str(), &text[n.range.clone()]))
            .collect();
        assert_eq!(
            inputs,
            [
                ("a.rs#trait X/fn f/params/parameter.1", "#[cfg(any())] _"),
                ("a.rs#trait X/fn f/params/x", "x: i32"),
                (
                    "a.rs#trait X/fn f/params/parameter.2",
                    "#[cfg(any())] /* first */ _"
                ),
                ("a.rs#trait X/fn f/params/parameter.3", "u8"),
            ]
        );
        Ok(())
    }

    #[test]
    fn generic_previews_include_outer_doc_comments() -> TestResult {
        let text = "fn f</// First type.\nT: Copy, /** Second type. */ #[allow(unused)] U, /* ordinary */ V>() {}";
        let outline = outline("a.rs", text)?;
        let previews: Vec<_> = outline
            .nodes
            .iter()
            .filter(|n| n.kind == "generic")
            .map(|n| &text[n.range.clone()])
            .collect();
        assert_eq!(
            previews,
            [
                "/// First type.\nT: Copy",
                "/** Second type. */ #[allow(unused)] U",
                "V",
            ]
        );
        Ok(())
    }

    #[test]
    fn items_in_signature_types_belong_to_the_nearest_outline_node() -> TestResult {
        let text =
            "fn f(input: [u8; { const N: usize = 1; N }]) -> [u8; { const M: usize = 2; M }] {}";
        let item = range("a.rs", text, "a.rs#fn f/const M")?;
        assert_eq!(&text[item], "const M: usize = 2;");
        let range = range("a.rs", text, "a.rs#fn f/params/input/const N")?;
        assert_eq!(&text[range], "const N: usize = 1;");
        Ok(())
    }

    #[test]
    fn where_predicate_owns_nested_items_and_absent_parts_have_empty_previews() -> TestResult {
        let text =
            "pub fn f() where [(); { const N: usize = 1; N }]: Sized {} trait X { fn ping(); }";
        let result = outline("a.rs", text)?;
        for (path, expected) in [
            (
                "a.rs#fn f/where",
                "where [(); { const N: usize = 1; N }]: Sized",
            ),
            (
                r"a.rs#fn f/where/\[(); { const N: usize = 1; N }\]: Sized/const N",
                "const N: usize = 1;",
            ),
            ("a.rs#fn f/body", "{}"),
            ("a.rs#trait X/fn ping/generic-params", ""),
            ("a.rs#trait X/fn ping/params", "()"),
            ("a.rs#trait X/fn ping/where", ""),
            ("a.rs#trait X/fn ping/body", ""),
        ] {
            let item = node(&result, path).ok_or_else(|| format!("no node {path}"))?;
            assert_eq!(&text[item.range.clone()], expected, "{path}");
        }
        Ok(())
    }

    #[test]
    fn only_function_where_predicates_get_nodes_with_their_full_written_bounds() -> TestResult {
        let text = "struct S<T>(T) where T: Send;
impl<T> S<T> where T: Copy {}
trait Contract where Self: Sized {
    fn read<'a, 'b, T>(&self) where T: Read +
        Write, 'b: 'a;
}
fn action<T>() where T: Clone, {}";
        let result = outline("a.rs", text)?;
        let rows: Vec<_> = result
            .nodes
            .iter()
            .filter(|node| node.type_tag == "rust.where-predicate")
            .map(|node| {
                (
                    node.path.as_str(),
                    node.label.as_str(),
                    &text[node.range.clone()],
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                (
                    "a.rs#trait Contract/fn read/where/T: Read + Write",
                    "T: Read + Write",
                    "T: Read +\n        Write"
                ),
                (
                    "a.rs#trait Contract/fn read/where/'b: 'a",
                    "'b: 'a",
                    "'b: 'a"
                ),
                ("a.rs#fn action/where/T: Clone", "T: Clone", "T: Clone"),
            ]
        );
        Ok(())
    }

    #[test]
    fn properties_on_rust_declarations() -> TestResult {
        use guest::properties::Guest as _;

        let text = "pub static EAST_FIELD: Gauge = init(); pub(crate) enum State { pub Ready, From(pub u8), At { pub addr: u16 } } struct S { count: usize } struct Pair(pub u8, bool); pub fn visible() {} type Alias = u8; const C: u8 = 1;";
        let outline = outline("a.rs", text)?;
        let groups = Component::properties(text.as_bytes().to_vec());
        let rows: Vec<_> = groups
            .iter()
            .flat_map(|g| {
                let node = &outline.nodes[g.node as usize + 1];
                g.properties.iter().map(move |p| {
                    (
                        node.label.as_str(),
                        p.name.as_str(),
                        p.value.as_str(),
                        p.inline,
                    )
                })
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("static EAST_FIELD", "visibility", "pub", true),
                ("static EAST_FIELD", "declared-type", "Gauge", true),
                ("enum State", "visibility", "pub(crate)", true),
                ("field", "declared-type", "u8", true),
                ("addr", "declared-type", "u16", true),
                ("count", "declared-type", "usize", true),
                ("field.1", "visibility", "pub", true),
                ("field.1", "declared-type", "u8", true),
                ("field.2", "declared-type", "bool", true),
                ("fn visible", "visibility", "pub", true),
                ("type Alias", "declared-type", "u8", true),
                ("const C", "declared-type", "u8", true),
            ]
        );
        Ok(())
    }

    #[test]
    fn item_kinds() -> TestResult {
        let text = "mod m {}\nimpl S {}\ntrait T {}\nfn f() {}\nstruct S;\nenum E {}\nunion U { a: u8 }\n\
                    const C: u8 = 1;\nstatic V: u8 = 1;\ntype A = u8;\nmacro_rules! m { () => {} }\nextern \"C\" {}\n";
        let outline = outline("src/lib.rs", text)?;
        let kinds: Vec<_> = outline
            .nodes
            .iter()
            .filter(|node| node.kind != "field")
            .map(|node| node.kind.as_str())
            .collect();
        assert_eq!(
            kinds,
            [
                "file",
                "mod",
                "impl",
                "trait",
                "fn",
                "generic-params",
                "params",
                "where",
                "body",
                "struct",
                "enum",
                "union",
                "const",
                "static",
                "type",
                "macro",
                "extern"
            ]
        );
        Ok(())
    }

    #[test]
    fn item_labels() -> TestResult {
        let text = "mod m {}\ntrait Scan {}\nstruct Engine;\nenum Kind {}\nunion Bits { i: u32 }\n\
                    const MAX: usize = 3;\nstatic mut COUNT: u32 = 0;\ntype Alias = u8;\n\
                    macro_rules! log { () => {} }\n";
        let top_level: Vec<_> = paths("src/lib.rs", text)?
            .into_iter()
            .filter(|path| path != "src/lib.rs#union Bits/i")
            .collect();
        assert_eq!(
            top_level,
            [
                "src/lib.rs",
                "src/lib.rs#mod m",
                "src/lib.rs#trait Scan",
                "src/lib.rs#struct Engine",
                "src/lib.rs#enum Kind",
                "src/lib.rs#union Bits",
                "src/lib.rs#const MAX",
                "src/lib.rs#static COUNT",
                "src/lib.rs#type Alias",
                "src/lib.rs#macro_rules! log",
            ]
        );
        Ok(())
    }

    #[test]
    fn declared_module() -> TestResult {
        let outline = outline("src/lib.rs", "mod engine;\n")?;
        assert_eq!(
            node(&outline, "src/lib.rs#mod engine").map(|n| n.kind.as_str()),
            Some("mod")
        );
        Ok(())
    }

    #[test]
    fn function_inside_a_function_body() -> TestResult {
        assert_eq!(
            paths(
                "src/lib.rs",
                "fn run() {\n    fn step() {}\n    step();\n}\n"
            )?,
            [
                "src/lib.rs",
                "src/lib.rs#fn run",
                "src/lib.rs#fn run/generic-params",
                "src/lib.rs#fn run/params",
                "src/lib.rs#fn run/where",
                "src/lib.rs#fn run/body",
                "src/lib.rs#fn run/body/fn step",
                "src/lib.rs#fn run/body/fn step/generic-params",
                "src/lib.rs#fn run/body/fn step/params",
                "src/lib.rs#fn run/body/fn step/where",
                "src/lib.rs#fn run/body/fn step/body",
            ]
        );
        Ok(())
    }

    #[test]
    fn public_async_function_with_generics() -> TestResult {
        assert_eq!(
            paths(
                "src/lib.rs",
                "pub async fn fetch<T: Send>(url: &str) -> T {\n    todo!()\n}\n"
            )?,
            [
                "src/lib.rs",
                "src/lib.rs#fn fetch",
                "src/lib.rs#fn fetch/generic-params",
                "src/lib.rs#fn fetch/generic-params/T",
                "src/lib.rs#fn fetch/params",
                "src/lib.rs#fn fetch/params/url",
                "src/lib.rs#fn fetch/where",
                "src/lib.rs#fn fetch/body",
            ]
        );
        Ok(())
    }

    #[test]
    fn two_functions_with_one_name() -> TestResult {
        let text = "#[cfg(unix)]\nfn home() {}\n\n#[cfg(windows)]\nfn home() {}\n";
        assert_eq!(
            paths("src/lib.rs", text)?,
            [
                "src/lib.rs",
                "src/lib.rs#fn home.1",
                "src/lib.rs#fn home.1/attribute.1",
                "src/lib.rs#fn home.1/generic-params",
                "src/lib.rs#fn home.1/params",
                "src/lib.rs#fn home.1/where",
                "src/lib.rs#fn home.1/body",
                "src/lib.rs#fn home.2",
                "src/lib.rs#fn home.2/attribute.1",
                "src/lib.rs#fn home.2/generic-params",
                "src/lib.rs#fn home.2/params",
                "src/lib.rs#fn home.2/where",
                "src/lib.rs#fn home.2/body",
            ]
        );
        Ok(())
    }

    #[test]
    fn trait_impl() -> TestResult {
        let text = "impl<T: Clone> From<T> for Engine where T: Send {\n    fn from(t: T) -> Self {\n        \
                    todo!()\n    }\n}\n";
        assert_eq!(
            paths("src/engine.rs", text)?,
            [
                "src/engine.rs",
                "src/engine.rs#impl From<T> for Engine",
                "src/engine.rs#impl From<T> for Engine/fn from",
                "src/engine.rs#impl From<T> for Engine/fn from/generic-params",
                "src/engine.rs#impl From<T> for Engine/fn from/params",
                "src/engine.rs#impl From<T> for Engine/fn from/params/t",
                "src/engine.rs#impl From<T> for Engine/fn from/where",
                "src/engine.rs#impl From<T> for Engine/fn from/body",
            ]
        );
        Ok(())
    }

    #[test]
    fn inherent_impl_and_trait_impl_of_one_type() -> TestResult {
        let text =
            "impl Engine {\n    fn new() {}\n}\n\nimpl Default for Engine {\n    fn new() {}\n}\n";
        assert_eq!(
            paths("src/engine.rs", text)?,
            [
                "src/engine.rs",
                "src/engine.rs#impl Engine",
                "src/engine.rs#impl Engine/fn new",
                "src/engine.rs#impl Engine/fn new/generic-params",
                "src/engine.rs#impl Engine/fn new/params",
                "src/engine.rs#impl Engine/fn new/where",
                "src/engine.rs#impl Engine/fn new/body",
                "src/engine.rs#impl Default for Engine",
                "src/engine.rs#impl Default for Engine/fn new",
                "src/engine.rs#impl Default for Engine/fn new/generic-params",
                "src/engine.rs#impl Default for Engine/fn new/params",
                "src/engine.rs#impl Default for Engine/fn new/where",
                "src/engine.rs#impl Default for Engine/fn new/body",
            ]
        );
        Ok(())
    }

    #[test]
    fn negative_and_unsafe_impls() -> TestResult {
        let text = "impl !Send for Engine {}\nunsafe impl Sync for Engine {}\n";
        assert_eq!(
            paths("src/engine.rs", text)?,
            [
                "src/engine.rs",
                "src/engine.rs#impl Send for Engine",
                "src/engine.rs#impl Sync for Engine"
            ]
        );
        Ok(())
    }

    #[test]
    fn function_in_an_extern_block() -> TestResult {
        let text = "extern \"C\" {\n    fn abs(x: i32) -> i32;\n}\n\nextern {}\n";
        assert_eq!(
            paths("src/ffi.rs", text)?,
            [
                "src/ffi.rs",
                "src/ffi.rs#extern \"C\"",
                "src/ffi.rs#extern \"C\"/fn abs",
                "src/ffi.rs#extern \"C\"/fn abs/generic-params",
                "src/ffi.rs#extern \"C\"/fn abs/params",
                "src/ffi.rs#extern \"C\"/fn abs/params/x",
                "src/ffi.rs#extern \"C\"/fn abs/where",
                "src/ffi.rs#extern \"C\"/fn abs/body",
                "src/ffi.rs#extern",
            ]
        );
        Ok(())
    }

    #[test]
    fn function_in_an_inline_module() -> TestResult {
        assert_eq!(
            paths("src/lib.rs", "mod tests {\n    fn helper() {}\n}\n")?,
            [
                "src/lib.rs",
                "src/lib.rs#mod tests",
                "src/lib.rs#mod tests/fn helper",
                "src/lib.rs#mod tests/fn helper/generic-params",
                "src/lib.rs#mod tests/fn helper/params",
                "src/lib.rs#mod tests/fn helper/where",
                "src/lib.rs#mod tests/fn helper/body",
            ]
        );
        Ok(())
    }

    #[test]
    fn items_of_a_trait() -> TestResult {
        let text = "trait Scan {\n    type Output;\n    const LIMIT: usize;\n    fn scan(&self) -> \
                    Self::Output;\n}\n";
        assert_eq!(
            paths("src/scan.rs", text)?,
            [
                "src/scan.rs",
                "src/scan.rs#trait Scan",
                "src/scan.rs#trait Scan/type Output",
                "src/scan.rs#trait Scan/const LIMIT",
                "src/scan.rs#trait Scan/fn scan",
                "src/scan.rs#trait Scan/fn scan/generic-params",
                "src/scan.rs#trait Scan/fn scan/params",
                "src/scan.rs#trait Scan/fn scan/params/self",
                "src/scan.rs#trait Scan/fn scan/where",
                "src/scan.rs#trait Scan/fn scan/body",
            ]
        );
        Ok(())
    }

    #[test]
    fn associated_items_of_an_impl() -> TestResult {
        let text = "impl Scan for Engine {\n    type Output = usize;\n    const LIMIT: usize = 3;\n    fn \
                    scan(&self) -> usize {\n        0\n    }\n}\n";
        let outline = outline("src/scan.rs", text)?;
        let kinds: Vec<_> = outline
            .nodes
            .iter()
            .map(|node| node.kind.as_str())
            .collect();
        assert_eq!(
            kinds,
            [
                "file",
                "impl",
                "type",
                "const",
                "fn",
                "generic-params",
                "params",
                "parameter",
                "where",
                "body"
            ]
        );
        Ok(())
    }

    #[test]
    fn named_field() -> TestResult {
        let outline = outline(
            "src/engine.rs",
            "pub struct Engine { files: Vec<String> }\n",
        )?;
        assert_eq!(
            node(&outline, "src/engine.rs#struct Engine/files").map(|n| n.kind.as_str()),
            Some("field")
        );
        Ok(())
    }

    #[test]
    fn enum_with_a_struct_variant_and_a_tuple_variant() -> TestResult {
        let text =
            "enum Entry {\n    File,\n    Dir { path: PathBuf },\n    Link(PathBuf, bool),\n}\n";
        let outline = outline("src/entry.rs", text)?;
        let rows: Vec<_> = outline
            .nodes
            .iter()
            .map(|node| format!("{} {}", node.kind, node.path))
            .collect();
        assert_eq!(
            rows,
            [
                "file src/entry.rs",
                "enum src/entry.rs#enum Entry",
                "variant src/entry.rs#enum Entry/File",
                "variant src/entry.rs#enum Entry/Dir",
                "field src/entry.rs#enum Entry/Dir/path",
                "variant src/entry.rs#enum Entry/Link",
                "field src/entry.rs#enum Entry/Link/field.1",
                "field src/entry.rs#enum Entry/Link/field.2"
            ]
        );
        Ok(())
    }

    #[test]
    fn fields_of_a_union_and_a_tuple_struct() -> TestResult {
        let text =
            "union Bits {\n    i: u32,\n    f: f32,\n}\n\nstruct Pair(pub u8, Vec<String>);\n";
        assert_eq!(
            paths("src/lib.rs", text)?,
            [
                "src/lib.rs",
                "src/lib.rs#union Bits",
                "src/lib.rs#union Bits/i",
                "src/lib.rs#union Bits/f",
                "src/lib.rs#struct Pair",
                "src/lib.rs#struct Pair/field.1",
                "src/lib.rs#struct Pair/field.2"
            ]
        );
        Ok(())
    }

    #[test]
    fn attribute_on_a_tuple_field() -> TestResult {
        let text = "struct Id(#[serde(skip)] pub u64);\n";
        let field = range("src/id.rs", text, "src/id.rs#struct Id/field.1")?;
        assert_eq!(field, offset(text, "#[serde")?..offset(text, ");")?);
        Ok(())
    }

    #[test]
    fn name_edits_cover_only_written_declarations_and_preserve_their_fingerprints() -> TestResult {
        use guest::editable_properties::Guest as _;
        use guest::property_actions::Guest as _;

        let text = concat!(
            "mod garden { struct Gauge { level: u8 } struct Tuple(crate::Gauge); union U { bits: u8 } ",
            "enum E { Green } type Count = u32; static STEP: u8 = 0; const EAST: u8 = 1; ",
            "macro_rules! read { () => {} } trait Observe { fn observe(&self); } ",
            "impl Observe for Gauge { fn observe(&self) {} } ",
            "fn reset<'a, T, const N: usize>(value: &'a T, (a, b): (u8, u8)) {} ",
            "const _: () = (); extern \"C\" { fn call(args: ...); } }"
        );
        let before = outline("a.rs", text)?;
        let discovered = Component::discover(text.as_bytes().to_vec())?;
        let mut names = Vec::new();
        for (index, node) in before.nodes.iter().skip(1).enumerate() {
            let index = u32::try_from(index)?;
            let edits = Component::edits(text.as_bytes().to_vec(), index)?;
            let name = edits
                .iter()
                .find(|edit| edit.property == "system.root.name");
            let in_catalog = discovered.iter().any(|group| {
                group.node == index && group.properties.iter().any(|key| key == "system.root.name")
            });
            assert_eq!(name.is_some(), in_catalog, "{}", node.path);
            let Some(name) = name else { continue };
            let old = &text[name.start as usize..name.end as usize];
            names.push(old);
            let (new, invalid) = if old.starts_with('\'') {
                ("'next", "next")
            } else {
                ("r#match", "'next")
            };
            assert!(
                Component::prepare(
                    text.as_bytes().to_vec(),
                    index,
                    "system.root.name".into(),
                    invalid.into()
                )
                .is_err()
            );
            let replacement = Component::prepare(
                text.as_bytes().to_vec(),
                index,
                "system.root.name".into(),
                new.into(),
            )?;
            assert_eq!((replacement.start, replacement.end), (name.start, name.end));
            assert_eq!(replacement.bytes, new.as_bytes());
            let mut changed = text.to_owned();
            changed.replace_range(name.start as usize..name.end as usize, new);
            let after = outline("a.rs", &changed)?;
            let updated = &after.nodes[index as usize + 1];
            assert_eq!(updated.fingerprint, node.fingerprint, "{}", node.path);
            assert!(updated.label.ends_with(new), "{}", updated.path);
        }
        assert_eq!(
            names,
            [
                "garden", "Gauge", "level", "Tuple", "U", "bits", "E", "Green", "Count", "STEP",
                "EAST", "read", "Observe", "observe", "observe", "reset", "'a", "T", "N", "value",
                "call", "args"
            ]
        );
        Ok(())
    }

    #[test]
    fn visibility_edits_cover_the_visible_declarations_and_stay_inside_their_nodes() -> TestResult {
        use guest::editable_properties::Guest as _;
        use guest::property_actions::Guest as _;

        let text = concat!(
            "const EAST_LADDER: usize = 1; pub static X: u32 = 0; type Number = u32; mod inner {} ",
            "struct S { _name: u8 } struct Tuple(#[cfg(test)] pub /* keep */ u8, &'static str, pub /*keep*/ [u8; 2]); ",
            "union U { a: u32 } enum E { A { a: u8 }, B(u8) } ",
            "trait T { fn f(); type A; const N: usize; } ",
            "impl T for S { fn f() {} type A = u8; const N: usize = 1; } ",
            "impl S { fn inherent() {} }"
        );
        let outline = outline("a.rs", text)?;
        let discovered = Component::discover(text.as_bytes().to_vec())?;
        let mut supported = Vec::new();
        for (index, node) in outline.nodes.iter().skip(1).enumerate() {
            let index = u32::try_from(index)?;
            let edits = Component::edits(text.as_bytes().to_vec(), index)?;
            let visibility = edits.iter().find(|edit| edit.property == "visibility");
            assert_eq!(
                visibility.is_some(),
                discovered.iter().any(|group| group.node == index
                    && group
                        .properties
                        .iter()
                        .any(|key| key == "rust.vis-item.visibility")),
                "{}",
                node.path
            );
            if let Some(edit) = visibility {
                assert_eq!(edit.target_type, "rust.vis-item");
                assert!(
                    node.range.start <= edit.start as usize && edit.end as usize <= node.range.end,
                    "{}",
                    node.path
                );
                let replacement = Component::prepare(
                    text.as_bytes().to_vec(),
                    index,
                    "visibility".into(),
                    "pub(crate)".into(),
                )?;
                let mut bytes = text.as_bytes().to_vec();
                bytes.splice(
                    replacement.start as usize..replacement.end as usize,
                    replacement.bytes,
                );
                let groups = <Component as guest::tags::Guest>::values(bytes)?;
                let fields = &groups
                    .iter()
                    .find(|group| group.node == index)
                    .ok_or("missing values")?
                    .fields;
                assert!(fields.iter().any(|field| field.owner == "vis-item" && field.name == "visibility" &&
                    matches!(&field.data, guest::tags::Value::Text(value) if value == "pub(crate)")), "{}", node.path);
                supported.push(node.path.as_str());
            }
        }
        assert_eq!(
            supported,
            [
                "a.rs#const EAST_LADDER",
                "a.rs#static X",
                "a.rs#type Number",
                "a.rs#mod inner",
                "a.rs#struct S",
                "a.rs#struct S/_name",
                "a.rs#struct Tuple",
                "a.rs#struct Tuple/field.1",
                "a.rs#struct Tuple/field.2",
                "a.rs#struct Tuple/field.3",
                "a.rs#union U",
                "a.rs#union U/a",
                "a.rs#enum E",
                "a.rs#trait T",
                "a.rs#impl S/fn inherent",
            ]
        );
        Ok(())
    }

    #[test]
    fn documented_struct() -> TestResult {
        let text = "/// The engine.\n#[derive(Debug)]\npub struct Engine;\n";
        assert_eq!(
            range("src/engine.rs", text, "src/engine.rs#struct Engine")?,
            0..51
        );
        Ok(())
    }

    #[test]
    fn block_doc_comment_and_blank_lines() -> TestResult {
        let text = "/** Runs. */\n\n#[inline]\n\nfn run() {}\n";
        assert_eq!(range("src/lib.rs", text, "src/lib.rs#fn run")?.start, 0);
        Ok(())
    }

    #[test]
    fn edited_doc_comment_changes_the_fingerprint() -> TestResult {
        let fingerprint = |doc: &str| -> Result<String, Box<dyn Error>> {
            let text = format!("impl Engine {{\n    /// {doc}\n    fn run() {{}}\n}}\n");
            let outline = outline("src/engine.rs", &text)?;
            let run = node(&outline, "src/engine.rs#impl Engine/fn run").ok_or("no fn run")?;
            Ok(run.fingerprint.clone())
        };
        assert_ne!(fingerprint("Runs.")?, fingerprint("Runs it.")?);
        Ok(())
    }

    #[test]
    fn ordinary_comment_between_a_doc_comment_and_its_item() -> TestResult {
        let text =
            "// Keep.\n#[cfg(any())]\n// Between.\n/// Runs it.\nfn run() {}\nfn next() {}\n";
        let owner = "src/lib.rs#fn run";
        let outline = outline("src/lib.rs", text)?;
        let run = node(&outline, owner).ok_or("missing function")?;
        assert_eq!(
            &text[run.range.clone()],
            "#[cfg(any())]\n// Between.\n/// Runs it.\nfn run() {}"
        );
        for (child, spelling) in [
            ("attribute.1", "#[cfg(any())]"),
            ("doc-comment.1", "/// Runs it."),
        ] {
            let item = node(&outline, &format!("{owner}/{child}")).ok_or("missing annotation")?;
            assert_eq!(text[item.range.clone()].trim_end(), spelling);
        }
        assert!(outline.nodes.iter().all(|n| n.kind != "comment"));
        Ok(())
    }

    #[test]
    fn inner_doc_comments_and_attributes_stay_with_the_container() -> TestResult {
        let text = "//! Crate.\n#![allow(dead_code)]\n\nmod engine {\n    //! Engine.\n    #![allow(unused)]\n    \
                    fn run() {}\n}\n";
        let outline = outline("src/lib.rs", text)?;
        let start = |path: &str| node(&outline, path).map(|n| n.range.start);
        for (path, spelling) in [
            ("src/lib.rs#doc-comment.1", "//! Crate."),
            ("src/lib.rs#attribute.1", "#![allow(dead_code)]"),
            ("src/lib.rs#mod engine/doc-comment.1", "//! Engine."),
            ("src/lib.rs#mod engine/attribute.1", "#![allow(unused)]"),
        ] {
            assert_eq!(start(path), Some(offset(text, spelling)?));
        }
        assert_eq!(
            start("src/lib.rs#mod engine"),
            Some(offset(text, "mod engine")?)
        );
        assert_eq!(
            start("src/lib.rs#mod engine/fn run"),
            Some(offset(text, "fn run")?)
        );
        Ok(())
    }

    #[test]
    fn documented_field_and_variant() -> TestResult {
        let text = "struct S { /// Field.\n #[allow(unused)] /* why */ pub a: u8 }\n\
                    struct T(#[allow(unused)] /* why */ pub u64);\n\
                    enum K { /** Variant. */ /* why */ #[cfg(test)] File }";
        let outline = outline("src/lib.rs", text)?;
        for (owner, children) in [
            (
                "struct S/a",
                vec![
                    ("doc-comment.1", "/// Field."),
                    ("attribute.1", "#[allow(unused)]"),
                ],
            ),
            (
                "struct T/field.1",
                vec![("attribute.1", "#[allow(unused)]")],
            ),
            (
                "enum K/File",
                vec![
                    ("doc-comment.1", "/** Variant. */"),
                    ("attribute.1", "#[cfg(test)]"),
                ],
            ),
        ] {
            let path = format!("src/lib.rs#{owner}");
            let owner = node(&outline, &path).ok_or("missing declaration")?;
            assert!(text[owner.range.clone()].starts_with(children[0].1));
            for (name, spelling) in children {
                let child = node(&outline, &format!("{path}/{name}")).ok_or("missing child")?;
                assert_eq!(text[child.range.clone()].trim_end(), spelling);
            }
        }
        Ok(())
    }

    #[test]
    fn imports_and_statements_are_not_nodes() -> TestResult {
        let text = "use std::fs;\nextern crate alloc;\n\nthread_local! { static X: u8 = 1; }\n\nfn main() {\n    \
                    let text = fs::read_to_string(\"a\").unwrap();\n}\n";
        assert_eq!(
            paths("src/main.rs", text)?,
            [
                "src/main.rs",
                "src/main.rs#fn main",
                "src/main.rs#fn main/generic-params",
                "src/main.rs#fn main/params",
                "src/main.rs#fn main/where",
                "src/main.rs#fn main/body",
            ]
        );
        Ok(())
    }
}
