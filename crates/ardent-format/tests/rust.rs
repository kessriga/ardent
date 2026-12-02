//! Snapshot tests: the outline of each Rust file in `tests/rust/`, as the `nodes` of its structure file, and the error
//! for a file with a syntax error.

mod common;

use std::error::Error;
use std::fs;
use std::path::Path;

use ardent_core::yaml;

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
    assert_eq!(ty.base, ["rust.impl"]);
    assert_eq!(ty.actions[0].child_type(), "rust.fn");
    let signature = rust
        .create_signatures(source, 2)?
        .pop()
        .ok_or("missing signature")?;
    assert_eq!(signature.child_type, "rust.fn");
    assert_eq!(signature.arguments[0].name, "name");
    assert!(signature.arguments[0].required);
    assert!(
        signature.arguments[0]
            .constraint
            .as_deref()
            .is_some_and(|text| text.contains("identifier"))
    );
    assert!(rust.create_signatures(source, 3)?.is_empty());
    assert!(rust.prepare_create(source, 2, "rust.fn", &[]).is_err());
    let (offset, bytes) = rust.prepare_create(source, 2, "rust.fn", &["reset".into()])?;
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
fn property_edits_match_the_selected_function() -> Result<(), Box<dyn Error>> {
    let mut rust = common::plugin("rust")?;
    let mut source = b"impl A { fn reset() {} }".to_vec();
    let tags = rust.tag_definitions()?;
    assert_eq!(tags["rust.fn"].set_properties, ["rust.fn.visibility"]);
    assert_eq!(
        tags["rust.return"].set_properties,
        ["rust.return.declared-type"]
    );
    assert!(tags["rust.parameter"].set_properties.is_empty());
    let edits = rust.property_edits(&source, 2)?;
    let edit = edits
        .iter()
        .find(|edit| edit.target_type == "rust.return")
        .ok_or("missing return grant")?;
    assert_eq!(edit.property, "declared-type");
    let (range, bytes) = rust.prepare_property(&source, 2, "declared-type", "u32")?;
    assert_eq!(range, edit.range);
    source.splice(range, bytes);
    assert_eq!(source, b"impl A { fn reset() -> u32 {} }");
    assert!(rust.property_edits(&source, 1)?.is_empty());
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
    let docs = "/// T is a value.\n".repeat(256);
    let src = format!("pub fn f<\n{docs}T: Copy>(arg: T) {{}}");
    let outline = rust.outline("api.rs", src.as_bytes())?;
    let generic = &outline.nodes[3];
    assert_eq!(generic.label, "T");
    assert_eq!(&src[generic.range.clone()], format!("{docs}T: Copy"));
    let props = rust.properties(src.as_bytes(), outline.nodes.len())?;
    assert_eq!(props[&3][0].value, "Copy");

    let inputs = vec!["_"; 1024].join(", ");
    let src = format!("#[cfg(any())] trait Legacy {{ fn f(#[cfg(any())] _, {inputs}); }}");
    let roots = rust.scan("legacy.rs", src.as_bytes())?;
    let parameters = &roots[0].children[0].children[1].children;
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
