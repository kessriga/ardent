//! Snapshot tests: the outline of each Rust file in `tests/rust/`, as the `nodes` of its structure file, and the error
//! for a file with a syntax error.

mod common;

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;

use ardent_core::actions::{ArgumentEditor, Initialization, NodeEditDeclaration, PrimaryAction};
use ardent_core::tags::TagReference;
use ardent_core::yaml;

#[test]
fn semantic_move_older_components_cannot_substitute_parameters() -> Result<(), Box<dyn Error>> {
    use ardent_format::move_parameters::Extent;
    let plugin = common::plugin("markdown")?;
    assert!(!plugin.supports_move_parameters()?);
    use ardent_format::related_moves::{CallerRequest, Extent as CallerExtent, Kind};
    assert!(
        plugin
            .related_callers(
                b"x",
                &[CallerRequest {
                    usage: CallerExtent { start: 0, end: 1 },
                    target: "crate::Control".into(),
                    change: Kind::Qualifier,
                }]
            )?
            .is_none()
    );
    let range = Extent { start: 0, end: 1 };
    assert!(
        plugin
            .move_parameters(b"T", range, &[], &[range])?
            .is_empty()
    );
    Ok(())
}

#[test]
fn semantic_move_related_moves_require_trait_implementations_on_both_sides()
-> Result<(), Box<dyn Error>> {
    use ardent_format::related_moves::{Extent, Pair};
    let rust = common::plugin("rust")?;
    let source = b"impl Engine for Motor { fn reset(){} }";
    let name = Extent { start: 27, end: 32 };
    let block = Extent { start: 0, end: 4 };
    let dest = b"impl Control for Motor {}";
    let pair = Pair { name, block };
    let transfers = rust
        .related_moves(source, dest, &[pair])?
        .ok_or("missing override")?;
    let [transfer] = transfers.as_slice() else {
        return Err("wrong number of overrides".into());
    };
    assert_eq!(transfer.insertion as usize, dest.len() - 1);
    assert_eq!(
        &source[transfer.item.start as usize..transfer.item.end as usize],
        b"fn reset(){}"
    );
    assert!(
        rust.related_moves(source, b"impl Motor {}", &[pair])?
            .is_none()
    );
    assert!(
        rust.related_moves(source, dest, &[pair, Pair { name: block, block }])?
            .is_none()
    );
    use ardent_format::related_moves::{CallerRequest, Kind};
    let caller = "fn call(m:&Motor) { <Motor as app::Engine>::reset(m); m.reset(); }";
    let at = |i: usize| Extent {
        start: i as u32,
        end: i as u32 + 5,
    };
    let request = |usage, change| CallerRequest {
        usage,
        target: "app::Control".into(),
        change,
    };
    let mut requests = [
        request(at(caller.find("reset").ok_or("usage")?), Kind::Qualifier),
        request(
            at(caller.rfind("reset").ok_or("method")?),
            Kind::CallerImport,
        ),
    ];
    let edits = rust
        .related_callers(caller.as_bytes(), &requests)?
        .ok_or("missing repairs")?;
    let [fix, import] = edits.as_slice() else {
        return Err("wrong number of caller repairs".into());
    };
    assert_eq!(
        &caller[fix.site.start as usize..fix.site.end as usize],
        "app::Engine"
    );
    assert_eq!(fix.text, "app::Control");
    assert_eq!((import.site.start, import.site.end), (0, 0));
    assert_eq!(import.text, "use app::Control as _;\n");
    requests[1].change = Kind::Qualifier;
    assert!(
        rust.related_callers(caller.as_bytes(), &requests)?
            .is_none()
    );
    Ok(())
}

#[test]
fn semantic_rename_inherits_its_offline_contract_and_uses_the_identifier_span()
-> Result<(), Box<dyn Error>> {
    use ardent_core::tags::{ActionVerb, TagDefinitions, ValueType};
    use ardent_format::bundled_rust_server;

    let mut rust = common::plugin("rust")?;
    assert!(rust.supports_move_parameters()?);
    let server = rust
        .language_server
        .as_ref()
        .ok_or("missing language server")?;
    assert_eq!(bundled_rust_server().as_deref(), Some("rust-analyzer"));
    assert_eq!(server.executable, "rust-analyzer");
    let inputs = ardent_format::patterns::compile(Path::new("."), &server.workspace_files)?;
    for file in [
        "Cargo.toml",
        "crates/app/Cargo.toml",
        ".cargo/config.toml",
        "crates/app/.cargo/config",
        "crates/app/rust-toolchain.toml",
    ] {
        assert!(inputs.matched(file, false).is_ignore(), "{file}");
    }
    assert!(inputs.matched("README.md", false).is_none());
    let [movement, rename] = server.commands.as_slice() else {
        return Err("expected Rust Move and Rename".into());
    };
    assert_eq!(movement.id, "rust.move");
    assert_eq!(movement.prototype, "lsp.move");
    assert_eq!(movement.target, "declaration");
    assert_eq!(
        movement.parent_types,
        ["rust.file", "rust.inherent-impl", "rust.mod", "rust.trait"]
    );
    let [destination] = movement.parameters.as_slice() else {
        return Err("Move requires one destination".into());
    };
    assert_eq!(destination.name, "destination");
    assert_eq!(destination.value_type, ValueType::NodePath);
    assert!(destination.required);
    assert_eq!(rename.id, "rust.rename");
    assert_eq!(rename.prototype, "lsp.rename");
    assert_eq!(rename.target, "identifier");
    assert!(rename.parent_types.is_empty());
    let [argument] = rename.parameters.as_slice() else {
        return Err("expected one argument".into());
    };
    assert_eq!(argument.name, "new-name");
    assert!(argument.required);
    assert_eq!(argument.value_type, ValueType::String);
    let signature = rename.parameters.clone();
    let mut catalog = TagDefinitions::default();
    catalog.resolve_formats(rust.tag_definitions()?, Default::default())?;
    assert!(catalog.accepts_subtree("rust.inherent-impl", &[], "rust.fn"));
    for owner in ["rust.trait", "rust.trait-impl"] {
        for child in ["rust.fn", "rust.type", "rust.const"] {
            assert!(catalog.accepts_subtree(owner, &[], child));
        }
    }
    assert!(!catalog.accepts_subtree("rust.inherent-impl", &[], "rust.const"));
    let tag = catalog
        .inspect_tag("rust.rename")
        .ok_or("missing Rust command tag")?;
    assert!(!tag.properties.contains(&"lsp.rename.new-name".into()));
    for id in ["rust.rename", "lsp.rename"] {
        assert_eq!(
            catalog.parameters(id, "system.action.arguments").as_ref(),
            Some(&signature)
        );
    }
    assert_eq!(tag.type_tag.as_deref(), Some("lsp.rename"));
    assert!(tag.tags.is_empty());
    let shared = catalog
        .inspect_tag("lsp.rename")
        .ok_or("missing shared command")?;
    assert_eq!(shared.type_tag.as_deref(), Some("system.action"));
    assert!(shared.tags.is_empty());
    assert!(!tag.properties.contains(&"lsp.rename.granted-by".into()));
    assert_eq!(
        catalog
            .tag_property_value("rust.rename", "system.action.arguments")
            .as_deref(),
        Some(r#"["new-name"]"#)
    );
    assert_eq!(
        catalog
            .tag_property_value("rust.rename", "lsp.rename.target")
            .as_deref(),
        Some("identifier")
    );
    let source = b"impl A {\n/// reset here\n#[doc(alias = \"reset\")]\npub fn reset(&self) {}\n}";
    let outline = rust.outline("a.rs", source)?;
    let index = outline
        .nodes
        .iter()
        .position(|node| node.path == "a.rs#impl A/fn reset")
        .ok_or("missing method")?;
    let movement = rust
        .relocation(source, &outline, index)?
        .ok_or("missing inherent move")?;
    assert_eq!(movement.semantic.as_deref(), Some("move"));
    assert!(!movement.structural);
    let edit = rust
        .property_edits(source, index)?
        .into_iter()
        .find(|edit| edit.key() == "system.root.name")
        .ok_or("missing name range")?;
    assert_eq!(&source[edit.range.start..], b"reset(&self) {}\n}");
    let declarations = b"mod nest {
struct Pair { left: u32 } enum State { Ready } union Bits { raw: u32 }
trait Read { type Output; } const LIMIT: u32 = 0; static COUNT: u32 = 0;
macro_rules! repeat { () => {} } fn free<T>(value: T) {} }";
    let outline = rust.outline("a.rs", declarations)?;
    let mut names = BTreeMap::new();
    for (index, node) in outline.nodes.iter().enumerate() {
        for edit in rust.property_edits(declarations, index)? {
            if edit.key() == "system.root.name" {
                names.insert(
                    std::str::from_utf8(&declarations[edit.range])?,
                    node.type_tag.as_str(),
                );
            }
        }
    }
    for (name, kind) in [
        ("nest", "mod"),
        ("Pair", "struct"),
        ("left", "field"),
        ("State", "enum"),
        ("Ready", "variant"),
        ("Bits", "union"),
        ("Read", "trait"),
        ("Output", "type"),
        ("LIMIT", "const"),
        ("COUNT", "static"),
        ("repeat", "macro"),
        ("free", "fn"),
        ("T", "generic"),
        ("value", "parameter"),
    ] {
        let owner = format!("rust.{kind}");
        assert_eq!(names.get(name).copied(), Some(owner.as_str()), "{name}");
        assert!(
            catalog
                .action_declarations(&owner, &[])?
                .iter()
                .any(|grant| {
                    grant.verb == ActionVerb::Workspace
                        && grant.target == "rust.rename"
                        && grant.granted_by == [owner.as_str()]
                }),
            "missing rename grant on {owner}"
        );
    }
    Ok(())
}

#[test]
fn semantic_rename_shorthands_use_the_field_or_value_insertion_point() -> Result<(), Box<dyn Error>>
{
    use ardent_format::RenameAdjustment::{InsertField, InsertValue, Remove};

    let source = "fn read(arg: u32, pair: Pair) {
    let _ = Pair { arg, right: arg };
    let Pair { ref /* keep */ mut arg, right: ref mut other } = pair;
}";
    let mut rust = common::plugin("rust")?;
    let expression = source.find("{ arg,").ok_or("missing shorthand")? + 2;
    let pattern = source.find("arg, right: ref").ok_or("missing binding")?;
    let modifier = source.find("ref /*").ok_or("missing modifier")?;
    let key = source.find("right: arg").ok_or("missing explicit field")?;
    let value = key + "right: ".len();
    let renamed = rust.rename_shorthands(source.as_bytes(), "rust.field", "arg")?;
    assert_eq!(
        renamed,
        BTreeMap::from([
            ((expression, expression + 3), InsertField(expression)),
            ((pattern, pattern + 3), InsertField(modifier)),
            ((key, key + 5), Remove(key..value)),
        ])
    );
    let field_pattern = source
        .find("right: ref")
        .ok_or("missing explicit pattern")?;
    let renamed = rust.rename_shorthands(source.as_bytes(), "rust.field", "other")?;
    assert_eq!(
        renamed[&(field_pattern, field_pattern + 5)],
        Remove(field_pattern..field_pattern + 7)
    );
    assert_eq!(
        rust.rename_shorthands(source.as_bytes(), "rust.parameter", "right")?,
        BTreeMap::from([
            ((expression, expression + 3), InsertValue(expression + 3)),
            ((value, value + 3), Remove(key + 5..value + 3)),
        ])
    );
    let mut markdown = common::plugin("markdown")?;
    assert!(
        markdown
            .rename_shorthands(source.as_bytes(), "markdown.field", "other")?
            .is_empty()
    );
    Ok(())
}

#[test]
fn create_in_the_selected_inherent_impl() -> Result<(), Box<dyn Error>> {
    let mut rust = common::plugin("rust")?;
    let source = b"impl A {}\nimpl A {}\nimpl Default for A {}\n";
    let outline = rust.outline("a.rs", source)?;
    let parent = &outline.nodes[2];
    assert_eq!(parent.type_tag, "rust.inherent-impl");
    assert_eq!(outline.nodes[3].type_tag, "rust.trait-impl");
    let definitions = rust.tag_definitions()?;
    let ty = &definitions[&parent.type_tag];
    assert_eq!(ty.tags, [TagReference::from("rust.impl")]);
    assert!(ty.actions.iter().any(|a| a.child_type() == "rust.fn"));
    let signature = rust
        .create_signatures(source, 2)?
        .into_iter()
        .find(|s| s.child_type == "rust.fn")
        .ok_or("missing signature")?;
    assert_eq!(signature.child_type, "rust.fn");
    assert_eq!(signature.properties[0].declaration, "system.root.name");
    assert!(signature.properties[0].required());
    assert_eq!(
        signature.properties[0].description.as_deref(),
        Some("The name of the function")
    );
    assert!(
        signature.properties[0]
            .constraint
            .as_deref()
            .is_some_and(|text| text.contains("identifier"))
    );
    assert!(
        rust.create_signatures(source, 3)?
            .iter()
            .all(|s| s.child_type != "rust.fn")
    );
    assert!(matches!(
        signature.resolve_values(&[])?,
        Initialization::Outstanding(_)
    ));
    let request = signature.named_request(&parent.path, "revision", &["--name=reset".into()])?;
    let Initialization::Complete(inputs) = signature.resolve_values(&request.initialization)?
    else {
        return Err("missing function input".into());
    };
    let (offset, bytes) = rust.prepare_creation(source, 2, &inputs)?;
    let mut candidate = source.to_vec();
    candidate.splice(offset..offset, bytes);
    let edited = rust.outline("a.rs", &candidate)?;
    let expected = format!("{}/fn reset", parent.path);
    assert!(
        edited
            .nodes
            .iter()
            .any(|node| node.type_tag == "rust.fn" && node.path == expected)
    );
    Ok(())
}

#[test]
fn a_created_field_exposes_its_writable_declared_type() -> Result<(), Box<dyn Error>> {
    let mut rust = common::plugin("rust")?;
    let mut bytes = b"struct Counters { #[keep] total: usize }".to_vec();
    let signature = rust
        .create_signatures(&bytes, 1)?
        .into_iter()
        .find(|s| s.child_type == "rust.field")
        .ok_or("missing rust.field")?;
    assert_eq!(
        signature
            .properties
            .iter()
            .map(|a| (a.declaration.as_str(), a.required()))
            .collect::<Vec<_>>(),
        [
            ("system.root.name", true),
            ("rust.field.declared-type", true)
        ]
    );
    let request = signature.named_request(
        "Counters",
        "revision",
        &["--declared-type=u32".into(), "--name=count".into()],
    )?;
    let Initialization::Complete(inputs) = signature.resolve_values(&request.initialization)?
    else {
        return Err("missing field input".into());
    };
    let (offset, insert) = rust.prepare_creation(&bytes, 1, &inputs)?;
    bytes.splice(offset..offset, insert);
    let outline = rust.outline("sample.rs", &bytes)?;
    let field = outline
        .nodes
        .iter()
        .position(|n| n.path == "sample.rs#struct Counters/count")
        .ok_or("missing created field")?;
    let (range, replacement) =
        rust.prepare_property(&bytes, field, "declared-type", "Option<u64>")?;
    bytes.splice(range, replacement);
    assert_eq!(
        bytes,
        b"struct Counters { #[keep] total: usize, count: Option<u64> }"
    );
    Ok(())
}

#[test]
fn property_edits_match_the_selected_function() -> Result<(), Box<dyn Error>> {
    let mut rust = common::plugin("rust")?;
    let mut source = b"impl A { fn reset() {} }".to_vec();
    let tags = rust.tag_definitions()?;
    assert_eq!(tags["rust.fn"].tags, [TagReference::from("rust.vis-item")]);
    assert_eq!(tags["rust.fn"].set_properties, ["rust.fn.return-type"]);
    assert_eq!(
        tags["rust.vis-item"].set_properties,
        ["rust.vis-item.visibility"]
    );
    assert_eq!(
        tags["rust.parameter"].set_properties,
        [
            "rust.parameter.declared-type",
            "rust.parameter.binding-mutable"
        ]
    );
    let edits = rust.property_edits(&source, 2)?;
    let edit = edits
        .iter()
        .find(|edit| edit.property == "return-type")
        .ok_or("missing return grant")?;
    assert_eq!(edit.target_type, "rust.fn");
    let (range, bytes) = rust.prepare_property(&source, 2, "return-type", "u32")?;
    assert_eq!(range, edit.range);
    source.splice(range, bytes);
    assert_eq!(source, b"impl A { fn reset() -> u32 {} }");
    assert!(rust.property_edits(&source, 1)?.is_empty());
    Ok(())
}

#[test]
fn intrinsic_edits_use_the_granted_range_on_the_written_node() -> Result<(), Box<dyn Error>> {
    let source = b"trait T { fn f(&self, (x, y): (i8, u8)); fn g(&self, mut value: u32) {} fn h(self: Box<Self>, u32, _: i16); }";
    let mut rust = common::plugin("rust")?;
    let tags = rust.tag_definitions()?;
    assert!(tags["rust.parameter"].edit_action.is_none());
    let receiver = &tags["rust.receiver"];
    assert_eq!(receiver.tags, [TagReference::from("rust.parameter")]);
    assert_eq!(receiver.set_properties, ["rust.receiver.receiver-form"]);
    assert_eq!(
        receiver.edit_action,
        Some(NodeEditDeclaration {
            action: PrimaryAction::SetProperty("rust.receiver.receiver-form".into()),
            editor: ArgumentEditor::SingleLine,
        })
    );
    assert_eq!(
        tags["rust.body"].edit_action,
        Some(NodeEditDeclaration {
            action: PrimaryAction::SetProperty("system.node.content".into()),
            editor: ArgumentEditor::SingleLine
        })
    );
    let outline = rust.outline("a.rs", source)?;
    let editable = rust
        .editable_properties(source, &outline)?
        .ok_or("missing property registry")?;
    for (index, node) in outline.nodes.iter().enumerate().filter(|(_, node)| {
        matches!(
            node.kind.as_str(),
            "params" | "generic-params" | "where" | "body"
        )
    }) {
        assert!(
            !editable
                .get(&index)
                .is_some_and(|keys| keys.iter().any(|key| key == "system.root.name")),
            "fixed child {} offers a name edit",
            node.path
        );
    }
    let edits = rust.content_edits(source)?;
    assert_eq!(edits.len(), 1);
    for (index, edit) in edits {
        assert!(edit.multiline);
        assert_eq!(edit.initial, "");
        assert_eq!(outline.nodes[index].label, "body");
        let (original, value) = ("", "\n // braces stay in source\n");
        assert_eq!(&source[edit.range.clone()], original.as_bytes());
        let (range, replacement) =
            rust.prepare_property(source, index, "system.node.content", value)?;
        assert_eq!(range, edit.range);
        assert_eq!(replacement, value.as_bytes());
    }
    let method = b"impl Observe for Gauge { fn observe(&self) { self.observe(); } }";
    let before = rust.outline("a.rs", method)?;
    let index = before
        .nodes
        .iter()
        .position(|node| node.label == "fn observe")
        .ok_or("missing trait method")?;
    let (range, bytes) = rust.prepare_property(method, index, "system.root.name", "record")?;
    assert_eq!(&method[range.clone()], b"observe");
    let mut renamed = method.to_vec();
    renamed.splice(range, bytes);
    assert_eq!(
        renamed,
        b"impl Observe for Gauge { fn record(&self) { self.observe(); } }"
    );
    let after = rust.outline("a.rs", &renamed)?;
    assert_eq!(
        after.nodes[index].fingerprint,
        before.nodes[index].fingerprint
    );
    assert_eq!(after.nodes[index].label, "fn record");
    let properties = rust.source_properties(source, &outline)?;
    for (index, _) in outline
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.kind == "parameter")
    {
        let editable_name = editable
            .get(&index)
            .is_some_and(|keys| keys.iter().any(|key| key == "system.root.name"));
        assert_eq!(editable_name, outline.nodes[index].label == "value");
        if editable_name {
            let edit = rust
                .property_edits(source, index)?
                .into_iter()
                .find(|e| e.property == "system.root.name")
                .ok_or("missing name range")?;
            assert_eq!(&source[edit.range.clone()], b"value");
            assert_eq!(
                rust.prepare_property(source, index, "system.root.name", "r#match")?,
                (edit.range, b"r#match".to_vec())
            );
            assert!(
                rust.prepare_property(source, index, "system.root.name", "mut value")
                    .is_err()
            );
        }
        let written = properties
            .properties
            .get(&index)
            .and_then(|rows| rows.iter().find(|row| row.name == "declared-type"));
        let key = "rust.parameter.declared-type";
        assert_eq!(
            editable
                .get(&index)
                .is_some_and(|keys| keys.iter().any(|k| k == key)),
            written.is_some()
        );
        if let Some(written) = written {
            let edit = rust
                .property_edits(source, index)?
                .into_iter()
                .find(|edit| edit.property == "declared-type")
                .ok_or("missing declared-type edit")?;
            let ty = &source[edit.range.clone()];
            assert_eq!(ty, written.value.as_bytes());
            assert_eq!(
                rust.prepare_property(source, index, "declared-type", "i64")?,
                (edit.range, b"i64".to_vec())
            );
        }
    }
    Ok(())
}

#[test]
fn receiver_form_and_binding_marker_preserve_the_parameter_paths() -> Result<(), Box<dyn Error>> {
    let source = b"impl A { fn f<'a>(#[keep] &self, mut /* keep */ arg: u32) {} }";
    let mut rust = common::plugin("rust")?;
    let tags = rust.tag_definitions()?;
    assert_eq!(
        tags["rust.parameter"]
            .boolean_markers
            .get("binding-mutable")
            .map(String::as_str),
        Some("mut")
    );
    let before = rust.outline("a.rs", source)?;
    let index = before
        .nodes
        .iter()
        .position(|node| node.type_tag == "rust.receiver")
        .ok_or("missing receiver")?;
    let binding = before
        .nodes
        .iter()
        .position(|node| node.type_tag == "rust.parameter" && node.label == "arg")
        .ok_or("missing arg parameter")?;
    let (range, value) =
        rust.prepare_property(source, index, "receiver-form", "self: Box<Self>")?;
    let mut after = source.to_vec();
    after.splice(range, value);
    let (range, value) = rust.prepare_property(&after, binding, "binding-mutable", "false")?;
    after.splice(range, value);
    assert_eq!(
        after,
        b"impl A { fn f<'a>(#[keep] self: Box<Self>, /* keep */ arg: u32) {} }"
    );
    let outline = rust.outline("a.rs", &after)?;
    assert_eq!(outline.nodes[index].type_tag, "rust.receiver");
    assert_eq!(outline.nodes[index].path, before.nodes[index].path);
    assert_eq!(outline.nodes[binding].path, before.nodes[binding].path);
    let properties = rust.source_properties(&after, &outline)?.properties;
    assert!(
        properties[&index]
            .iter()
            .any(|row| row.name == "receiver-form" && row.value == "self: Box<Self>")
    );
    assert!(
        properties[&binding]
            .iter()
            .any(|row| row.name == "binding-mutable" && row.value == "false")
    );
    Ok(())
}

fn outline_yaml(name: &str) -> Result<String, Box<dyn Error>> {
    let source = fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/rust")
            .join(name),
    )?;
    Ok(yaml::to_string(
        &common::plugin("rust")?.outline(name, &source)?,
    )?)
}

#[test]
fn inline_modules_and_items_in_function_bodies() -> Result<(), Box<dyn Error>> {
    insta::assert_snapshot!(outline_yaml("modules.rs")?);
    Ok(())
}

#[test]
fn structs_enums_traits_and_impl_blocks() -> Result<(), Box<dyn Error>> {
    insta::assert_snapshot!(outline_yaml("types.rs")?);
    Ok(())
}

/// The file stays inline, so that a sync of this repository finds no Rust file with a syntax error.
#[test]
fn syntax_error() -> Result<(), Box<dyn Error>> {
    let source =
        "impl Engine {\n    pub fn run(&self) {}\n\n    fn helper(\n\n    fn after(&self) {}\n}\n";
    let Err(err) = common::plugin("rust")?.scan("broken.rs", source.as_bytes()) else {
        return Err("the scan found no syntax error".into());
    };
    insta::assert_snapshot!(err.to_string());
    Ok(())
}

#[test]
fn packaged_syntax_spans() -> Result<(), Box<dyn Error>> {
    use ardent_core::highlight::Category::{Comment, Keyword, StringLiteral};
    let source = r##"pub fn sample() { let s = r#"fn"#; /* let */ let b = "if"; assert!(if true { r#else } else { false }); } // fn"##;
    let expected = [
        ("pub", Keyword),
        ("fn", Keyword),
        ("let", Keyword),
        (r##"r#"fn"#"##, StringLiteral),
        ("/* let */", Comment),
        ("let", Keyword),
        (r#""if""#, StringLiteral),
        ("if", Keyword),
        ("true", Keyword),
        ("else", Keyword),
        ("false", Keyword),
        ("// fn", Comment),
    ];
    let spans = common::plugin("rust")?.highlight(source.as_bytes())?;
    let actual: Vec<_> = spans
        .into_iter()
        .map(|span| (&source[span.range], span.category))
        .collect();
    assert_eq!(actual, expected);
    Ok(())
}

#[test]
fn long_signature_annotations_fit_the_scan_and_property_budgets() -> Result<(), Box<dyn Error>> {
    let mut rust = common::plugin("rust")?;
    let definitions = rust.tag_definitions()?;
    for tag in ["rust.doc-comment", "rust.attribute"] {
        assert!(
            definitions
                .get(tag)
                .and_then(|d| d.description.as_deref())
                .is_some_and(|s| !s.is_empty()),
            "{tag}"
        );
    }
    let docs = "/// T is a value.\n".repeat(256);
    let src = format!("pub fn f<\n{docs}T: Copy>(arg: T) {{}}");
    let outline = rust.outline("api.rs", src.as_bytes())?;
    let generic = &outline.nodes[3];
    assert_eq!(generic.label, "T");
    assert_eq!(&src[generic.range.clone()], format!("{docs}T: Copy"));
    assert_eq!(
        outline
            .nodes
            .iter()
            .filter(|n| n.type_tag == "rust.doc-comment")
            .count(),
        256
    );
    let props = rust.properties(src.as_bytes(), outline.nodes.len())?;
    assert_eq!(props[&3][0].value, "Copy");

    let inputs = vec!["_"; 1024].join(", ");
    let src = format!("#[cfg(any())] trait Legacy {{ fn f(#[cfg(any())] _, {inputs}); }}");
    let roots = rust.scan("legacy.rs", src.as_bytes())?;
    let method = roots[0]
        .children
        .iter()
        .find(|node| node.kind == "fn")
        .ok_or("missing trait method")?;
    let parameters = &method
        .children
        .iter()
        .find(|node| node.kind == "params")
        .ok_or("missing parameter list")?
        .children;
    assert_eq!(parameters.len(), 1025);
    assert_eq!(&src[parameters[0].range.clone()], "#[cfg(any())] _");
    assert!(parameters[1..].iter().all(|p| &src[p.range.clone()] == "_"));
    Ok(())
}

#[test]
fn contextual_words_in_macro_tokens() -> Result<(), Box<dyn Error>> {
    use ardent_core::highlight::Category::{Comment, Keyword};
    let source = concat!(
        "fn f() { let union = 1; let default = 2; let raw = 3; ",
        "dbg!(union, default, raw, r#union, &raw const raw, && /* ref */ raw mut raw); } ",
        "items!(union U { x: u32 } default fn f() {}); ",
        "fn g() { inspect!({ for union in xs {} }); } ",
        "items!(fn h<'union>(x: &'union u32) {} fn j<'default>(x: &'default fn()) {});"
    );
    let spans = common::plugin("rust")?.highlight(source.as_bytes())?;
    let actual: Vec<_> = spans
        .into_iter()
        .map(|s| (&source[s.range], s.category))
        .collect();
    assert_eq!(
        actual,
        [
            ("fn", Keyword),
            ("let", Keyword),
            ("let", Keyword),
            ("let", Keyword),
            ("raw", Keyword),
            ("const", Keyword),
            ("/* ref */", Comment),
            ("raw", Keyword),
            ("mut", Keyword),
            ("union", Keyword),
            ("default", Keyword),
            ("fn", Keyword),
            ("fn", Keyword),
            ("for", Keyword),
            ("in", Keyword),
            ("fn", Keyword),
            ("fn", Keyword),
            ("fn", Keyword),
        ]
    );
    Ok(())
}
