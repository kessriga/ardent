use ardent_core::outline::{self, Outline};
use ardent_format_guest::creation_arguments::{Guest as ArgumentMetadata, ValueType};

use super::*;

fn outline(text: &str) -> Result<Outline, String> {
    let scanned = ENGINE.with(|engine| {
        engine
            .as_ref()
            .map_err(ToString::to_string)?
            .scan(text.as_bytes())
            .map_err(|e| e.to_string())
    })?;
    let mut outline = Outline::build("rust", "a.rs", text.as_bytes(), &scanned);
    for group in <Component as ardent_format_guest::tags::Guest>::values(text.as_bytes().into())? {
        outline.nodes[group.node as usize + 1].type_tag = format!("rust.{}", group.tag);
    }
    Ok(outline)
}

fn parent(text: &str, path: &str) -> Result<Option<u32>, String> {
    let outline = outline(text)?;
    let index = outline
        .nodes
        .iter()
        .position(|n| n.path == path)
        .ok_or_else(|| format!("no parent {path}"))?;
    Ok(index.checked_sub(1).map(|i| i as u32))
}

fn create(text: &str, path: &str, child: &str, arguments: &[&str]) -> Result<String, String> {
    let mut source = text.as_bytes().to_vec();
    let insert = Component::prepare(
        source.clone(),
        parent(text, path)?,
        format!("rust.{child}"),
        arguments.iter().map(|s| (*s).into()).collect(),
    )?;
    let offset = insert.offset as usize;
    source.splice(offset..offset, insert.bytes);
    String::from_utf8(source).map_err(|e| e.to_string())
}

fn sample(child: &str, name: &str) -> &'static str {
    match name {
        "declaration" if child == "generic" => "U: Send",
        "declaration" => "T: Copy",
        "name" => "Fresh",
        "declared-type" => "u32",
        "field-name" => "first",
        "trait" => "Display",
        "initializer" => "0",
        "receiver-form" => "&mut self",
        "meta" => "allow(unused)",
        "content" => "Documentation.",
        "abi" => "C",
        _ => "",
    }
}

#[test]
fn every_grant_produces_a_direct_child_and_preserves_existing_parentage() -> Result<(), String> {
    use std::collections::BTreeSet;
    let cases = [
        ("file", "fn old() {}", "a.rs"),
        ("mod", "mod m { fn old() {} }", "a.rs#mod m"),
        (
            "body",
            "fn f() { #![allow(unused)] /// keep\n fn old() {} 42 }",
            "a.rs#fn f/body",
        ),
        ("inherent-impl", "impl S { fn old(){} }", "a.rs#impl S"),
        ("trait-impl", "impl Trait for S {}", "a.rs#impl Trait for S"),
        ("trait", "trait T { type Existing; }", "a.rs#trait T"),
        (
            "extern",
            "unsafe extern \"C\" { fn old(); }",
            "a.rs#extern \"C\"",
        ),
        (
            "struct",
            "struct S { #[a] existing: usize }",
            "a.rs#struct S",
        ),
        ("struct", "struct S(#[a] pub usize);", "a.rs#struct S"),
        (
            "field",
            "struct S(#[a] pub usize);",
            "a.rs#struct S/field.1",
        ),
        (
            "field",
            "struct S { #[a] existing: usize }",
            "a.rs#struct S/existing",
        ),
        ("enum", "enum E { A }", "a.rs#enum E"),
        ("union", "union U { f: usize }", "a.rs#union U"),
        ("variant", "enum E { V { f: usize } }", "a.rs#enum E/V"),
        ("variant", "enum E { V(usize) }", "a.rs#enum E/V"),
        (
            "params",
            "impl S { fn f(a: usize) {} }",
            "a.rs#impl S/fn f/params",
        ),
        ("where", "fn f<T>() {}", "a.rs#fn f/where"),
        ("where", "fn f<T>() where T: Clone {}", "a.rs#fn f/where"),
        ("generic-params", "fn f() {}", "a.rs#fn f/generic-params"),
        ("generic-params", "fn f<T>() {}", "a.rs#fn f/generic-params"),
        ("fn", "#[x] fn f() {}", "a.rs#fn f"),
        ("parameter", "fn f(t: usize) {}", "a.rs#fn f/params/t"),
        ("generic", "fn f<T>() {}", "a.rs#fn f/generic-params/T"),
        ("const", "const C: u8 = 0;", "a.rs#const C"),
        ("static", "static C: u8 = 0;", "a.rs#static C"),
        ("type", "type C = u8;", "a.rs#type C"),
        (
            "macro",
            "macro_rules! m { () => {} }",
            "a.rs#macro_rules! m",
        ),
    ];
    let mut seen = BTreeSet::new();
    for (tag, text, path) in cases {
        let before = outline(text)?;
        for signature in Component::signatures(text.as_bytes().into(), parent(text, path)?)? {
            let child = signature.child_type.trim_start_matches("rust.");
            let structure = <Component as ardent_format_guest::creation_drafts::Guest>::describe(
                text.as_bytes().into(),
                parent(text, path)?,
                signature.child_type.clone(),
                signature.arguments.iter().map(|a| a.name.clone()).collect(),
            )?;
            let mut args = Vec::new();
            for argument in signature.arguments {
                let metadata = <Component as ArgumentMetadata>::describe(
                    text.as_bytes().into(),
                    parent(text, path)?,
                    signature.child_type.clone(),
                    argument.name.clone(),
                )
                .ok_or("missing metadata")?;
                assert!(matches!(metadata.value_type, ValueType::Text));
                assert!(!metadata.description.is_empty());
                assert!(metadata.constraint.is_some());
                if (child, argument.name.as_str()) == ("fn", "name") {
                    assert_eq!(metadata.description, "The name of the function");
                }
                args.push(sample(child, &argument.name));
            }
            let draft = create(text, path, child, &args)?;
            let after =
                outline(&draft).map_err(|e| format!("{tag} -> {child} in {draft:?}: {e}"))?;
            let direct = |o: &Outline| {
                o.nodes
                    .iter()
                    .filter(|n| outline::parent_path(&n.path) == Some(path))
                    .count()
            };
            assert_eq!(
                direct(&after),
                direct(&before) + 1,
                "{tag} -> {child}: {draft}"
            );
            let same_type = |o: &Outline| {
                o.nodes
                    .iter()
                    .filter(|n| {
                        outline::parent_path(&n.path) == Some(path)
                            && n.type_tag == signature.child_type
                    })
                    .count()
            };
            assert_eq!(
                same_type(&after),
                same_type(&before) + 1,
                "{path} -> {child} in {draft}"
            );
            let added = Component::prepare(
                text.as_bytes().into(),
                parent(text, path)?,
                signature.child_type.clone(),
                args.iter().map(|v| (*v).into()).collect(),
            )?;
            let start = added.offset as usize;
            let created = after
                .nodes
                .iter()
                .find(|n| {
                    outline::parent_path(&n.path) == Some(path)
                        && n.type_tag == signature.child_type
                        && n.range.start >= start
                        && n.range.end <= start + added.bytes.len()
                })
                .ok_or("missing bound child")?;
            let groups =
                <Component as ardent_format_guest::tags::Guest>::values(draft.as_bytes().into())?;
            for (binding, value) in structure.properties.iter().zip(&args) {
                let owner = if binding.owner == "." {
                    created
                } else {
                    after
                        .nodes
                        .iter()
                        .find(|n| {
                            outline::parent_path(&n.path) == Some(&created.path)
                                && n.type_tag == "rust.field"
                        })
                        .ok_or("no first field")?
                };
                let index = after
                    .nodes
                    .iter()
                    .position(|n| n.path == owner.path)
                    .ok_or("missing owner")?;
                let fields = &groups
                    .iter()
                    .find(|group| group.node as usize + 1 == index)
                    .ok_or_else(|| {
                        format!(
                            "no source projection on {} for {} in {draft}",
                            owner.path, binding.declaration
                        )
                    })?
                    .fields;
                assert!(
                    fields.iter().any(|field| {
                        let key = if matches!(field.owner.as_str(), "system.root" | "system.node") {
                            format!("{}.{}", field.owner, field.name)
                        } else {
                            format!("rust.{}.{}", field.owner, field.name)
                        };
                        key == binding.declaration && matches!(&field.data, ardent_format_guest::tags::Value::Text(written) if written == value)
                    }),
                    "{tag} -> {child} {} {value} in {draft}", binding.declaration
                );
            }
            for old in &before.nodes {
                // Repeated annotations acquire numeric path suffixes; their source still belongs to the declaration.
                if matches!(old.kind.as_str(), "attribute" | "doc-comment") {
                    let bytes = &text[old.range.clone()];
                    assert!(
                        after.nodes.iter().any(|n| n.kind == old.kind
                            && outline::parent_path(&n.path) == outline::parent_path(&old.path)
                            && &draft[n.range.clone()] == bytes),
                        "{tag} -> {child}: lost {old:?} in {draft}"
                    );
                } else {
                    assert!(
                        after.nodes.iter().any(|n| n.path == old.path),
                        "{tag} -> {child}: lost {} in {draft}",
                        old.path
                    );
                }
            }
            seen.insert((tag, child.to_owned()));
        }
    }
    let rows = [
        (
            &["file", "mod", "body"][..],
            &[
                "mod",
                "inherent-impl",
                "trait-impl",
                "trait",
                "fn",
                "struct",
                "enum",
                "union",
                "const",
                "static",
                "type",
                "macro",
                "extern",
            ][..],
        ),
        (&["inherent-impl", "trait"], &["fn", "const", "type"]),
        (&["extern"], &["fn", "static", "type"]),
        (&["struct", "union", "variant"], &["field"]),
        (&["enum"], &["variant"]),
        (&["params"], &["parameter", "receiver"]),
        (&["generic-params"], &["generic"]),
        (&["where"], &["where-predicate"]),
        (
            &[
                "file",
                "body",
                "mod",
                "inherent-impl",
                "trait-impl",
                "trait",
                "fn",
                "struct",
                "enum",
                "union",
                "const",
                "static",
                "type",
                "macro",
                "extern",
                "field",
                "variant",
                "generic",
                "parameter",
            ],
            &["attribute", "doc-comment"],
        ),
    ];
    let expected = rows
        .iter()
        .flat_map(|(parents, children)| {
            parents.iter().flat_map(move |parent| {
                children
                    .iter()
                    .map(move |child| (*parent, (*child).to_owned()))
            })
        })
        .collect();
    assert_eq!(seen, expected);
    assert_eq!(seen, pairs().map(|(p, c)| (p, c.to_owned())).collect());
    Ok(())
}

#[test]
fn field_arguments_follow_the_container_and_check_the_full_type() -> Result<(), String> {
    let named = "struct S { // keep\r\n old: usize,\r\n}";
    let tuple = "struct S(pub usize,);";
    for (source, expected) in [
        (named, vec!["name", "declared-type"]),
        (tuple, vec!["declared-type"]),
    ] {
        let signature = Component::signatures(source.as_bytes().into(), Some(0))?
            .into_iter()
            .find(|s| s.child_type == "rust.field")
            .ok_or("missing field")?;
        assert_eq!(
            signature
                .arguments
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>(),
            expected
        );
    }
    let draft = create(named, "a.rs#struct S", "field", &["count", "u32"])?;
    assert!(draft.contains("// keep\r\n old: usize, count: u32,\r\n"));
    assert!(
        outline(&draft)?
            .nodes
            .iter()
            .any(|n| n.path == "a.rs#struct S/count")
    );
    for args in [
        &["count"][..],
        &["old", "u32"],
        &["count", "u32, extra: bool"],
        &["count", "u32", "extra"],
    ] {
        assert!(create(named, "a.rs#struct S", "field", args).is_err());
    }
    assert!(create(tuple, "a.rs#struct S", "field", &["u32"]).is_ok());
    assert!(create(tuple, "a.rs#struct S", "field", &["n", "u32"]).is_err());
    Ok(())
}

#[test]
fn only_methods_without_receivers_allow_receiver_creation() -> Result<(), String> {
    for (source, path) in [
        ("fn f() {}", "a.rs#fn f/params"),
        (
            "impl A {fn f(self: Box<Self>) {}}",
            "a.rs#impl A/fn f/params",
        ),
    ] {
        assert!(create(source, path, "receiver", &["&self"]).is_err());
    }
    let draft = create(
        "trait A { fn f(x: u8); }",
        "a.rs#trait A/fn f/params",
        "receiver",
        &["&self"],
    )?;
    assert_eq!(draft, "trait A { fn f(&self, x: u8); }");
    Ok(())
}

#[test]
fn inserts_before_variadics_and_retains_their_annotations() -> Result<(), String> {
    let source = "unsafe extern \"C\" { fn v(n: u32, #[keep] args: ...); }";
    let draft = create(
        source,
        "a.rs#extern \"C\"/fn v/params",
        "parameter",
        &["x", "u8"],
    )?;
    assert_eq!(draft, source.replace("#[keep]", "x: u8, #[keep]"));
    Ok(())
}

#[test]
fn discovery_and_direct_submission_agree_on_absent_bodies_and_unit_fields() -> Result<(), String> {
    for (source, path, child, args) in [
        ("mod n;", "a.rs#mod n", "fn", &["f"][..]),
        (
            "impl Trait for S {}",
            "a.rs#impl Trait for S",
            "fn",
            &["f"][..],
        ),
        (
            "trait T {fn f();}",
            "a.rs#trait T/fn f/body",
            "fn",
            &["g"][..],
        ),
        (
            "trait T {fn f();}",
            "a.rs#trait T/fn f/body",
            "attribute",
            &["allow(unused)"][..],
        ),
        ("enum E { A }", "a.rs#enum E/A", "field", &["x", "u8"][..]),
        ("struct S;", "a.rs#struct S", "field", &["x", "u8"][..]),
    ] {
        let offers = Component::signatures(source.as_bytes().into(), parent(source, path)?)?;
        assert!(
            offers
                .iter()
                .all(|s| s.child_type != format!("rust.{child}"))
        );
        assert!(create(source, path, child, args).is_err());
    }
    Ok(())
}

#[test]
fn a_file_annotation_keeps_the_byte_order_mark_and_shebang_at_the_start() -> Result<(), String> {
    for (text, prefix) in [
        ("\u{feff}fn f() {}", "\u{feff}#![allow(unused)]\n"),
        (
            "\u{feff}#!/usr/bin/env rust-script\r\nfn f() {}",
            "\u{feff}#!/usr/bin/env rust-script\r\n#![allow(unused)]\r\n",
        ),
    ] {
        let draft = create(text, "a.rs", "attribute", &["allow(unused)"])?;
        assert!(draft.starts_with(prefix), "{draft:?}");
        outline(&draft)?;
    }
    Ok(())
}

#[test]
fn duplicate_generics_and_attributes_inside_parameter_declarations_are_checked()
-> Result<(), String> {
    let source = "fn f<'a, T, const N: usize>() {}";
    let path = "a.rs#fn f/generic-params";
    for existing in ["T: Copy", "const T: usize", "'a: 'static", "N"] {
        assert!(
            create(source, path, "generic", &[existing]).is_err(),
            "{existing}"
        );
    }
    let draft = create(source, path, "generic", &["#[allow(unused)] 'b"])?;
    assert!(draft.contains("fn f<#[allow(unused)] 'b, 'a"), "{draft}");
    Ok(())
}

#[test]
fn appending_a_field_leaves_the_previous_fields_trailing_comment_on_its_line() -> Result<(), String>
{
    let source = "struct S {\r\n    pub old: usize, // allocated elsewhere\r\n}\r\n";
    let draft = create(source, "a.rs#struct S", "field", &["new", "u32"])?;
    assert!(
        draft.contains("pub old: usize, // allocated elsewhere\r\n"),
        "{draft}"
    );
    outline(&draft)?;
    Ok(())
}

#[test]
fn function_generics_reject_defaults_even_in_an_empty_list() {
    for source in ["fn f() {}", "fn f<U>() {}"] {
        for declaration in ["T = u8", "const N: usize = 1"] {
            let result = create(
                source,
                "a.rs#fn f/generic-params",
                "generic",
                &[declaration],
            );
            assert!(
                result.is_err_and(|e| e.contains("cannot have defaults")),
                "{declaration}"
            );
        }
    }
}

#[test]
fn parameter_names_check_nested_bindings_and_ignore_field_labels() {
    let source = "fn f((x, y): (u8, u8), Point { source: ref alias, short }: Point) {}";
    let add = |name| create(source, "a.rs#fn f/params", "parameter", &[name, "u8"]);
    for name in ["x", "y", "alias", "short"] {
        assert!(
            add(name).is_err_and(|e| e.contains("already in use")),
            "{name}"
        );
    }
    for name in ["source", "Point", "fresh"] {
        assert!(add(name).is_ok(), "{name}");
    }
}

#[test]
fn explicit_imports_bind_the_alias_in_the_selected_scope() {
    let source = "mod m { pub use std::io::{self, Read, Write as Writer}; use std::fmt::*; }";
    let add = |name| create(source, "a.rs#mod m", "struct", &[name]);
    for name in ["io", "Read", "Writer"] {
        assert!(
            add(name).is_err_and(|e| e.contains("already in use")),
            "{name}"
        );
    }
    for name in ["Write", "fmt", "Display"] {
        assert!(add(name).is_ok(), "{name}");
    }
    assert!(create(source, "a.rs#mod m", "fn", &["io"]).is_ok());
    assert!(create(source, "a.rs", "struct", &["Read"]).is_ok());
}

#[test]
fn known_local_imports_only_reserve_their_own_namespace() {
    let source =
        "mod m { pub struct Record {} pub fn f() {} } use self::m::{Record as Item, f as F};";
    assert!(create(source, "a.rs", "struct", &["Item"]).is_err());
    assert!(create(source, "a.rs", "fn", &["Item"]).is_ok());
    assert!(create(source, "a.rs", "fn", &["F"]).is_err());
    assert!(create(source, "a.rs", "struct", &["F"]).is_ok());
    let both = "mod m { pub struct Record {} pub use std::mem::drop as Record; } use self::m::Record as Item;";
    assert!(create(both, "a.rs", "fn", &["Item"]).is_err());
}
