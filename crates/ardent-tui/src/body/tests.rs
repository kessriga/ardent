use super::*;

fn body(source: &str) -> BodyText {
    let open = source.find('{').expect("test function body");
    let close = source.rfind('}').expect("test function body");
    BodyText::from_source(source.as_bytes(), open + 1..close).expect("valid interior")
}

#[test]
fn projects_crlf_tabs_and_nested_code_to_its_original_byte_offsets() {
    let source =
        "\tfn f() {\r\n\t\tlet café = 2;\r\n\t\tif café {\r\n\t\t\tcall();\r\n\t\t}\r\n\t}";
    let view = body(source);
    assert_eq!(view.text(), "let café = 2;\r\nif café {\r\n\tcall();\r\n}");
    for (offset, byte) in view.text().bytes().enumerate() {
        let original = view
            .source_offset(offset)
            .expect("display byte has a source");
        assert_eq!(source.as_bytes()[original], byte);
    }
    assert_eq!(view.source_offset(view.text().len() + 1), None);
    assert_eq!(view.to_source(view.text()), &source[view.interior()]);
    assert_eq!(view.preferred_newline(), "\r\n");
    let saved = view.to_source(&view.text().replace("call();", "call();\r\n\textra();"));
    assert!(saved.contains("\r\n\t\t\tcall();\r\n\t\t\textra();\r\n"));
}

#[test]
fn preserves_existing_inline_spacing_and_expands_new_multiline_contents() {
    assert_eq!(body("fn f(){ x() }").to_source("y()"), " y() ");
    assert_eq!(body("fn f(){x()}").to_source("y()"), "y()");
    assert_eq!(body("fn f(){}").to_source("1"), " 1 ");
    assert_eq!(body("fn f(){}").to_source("// note"), "\n    // note\n");
    assert_eq!(
        body("fn f(){}").to_source("let s = \"//\";"),
        " let s = \"//\"; "
    );
    let nearby = "fn empty() {}\nfn other() {\n\twork();\n}";
    let start = nearby.find('{').expect("empty body") + 1;
    let empty = BodyText::from_source(nearby.as_bytes(), start..start).expect("empty body");
    assert_eq!(empty.to_source("a();\nb();"), "\n\ta();\n\tb();\n");
    assert_eq!(
        body("  fn f() {\r\n    work();\r\n  }").to_source(""),
        "\r\n  "
    );
    for source in [
        "fn f(){   }",
        "  fn f() {\n    \n  }",
        "  fn f(){\r\n\r\n\r\n  }",
    ] {
        let empty = body(source);
        assert!(empty.text().is_empty());
        assert_eq!(empty.to_source(""), &source[empty.interior()]);
    }
    let nested = "impl T\r\n\tfn f() {}\r\n";
    assert_eq!(
        body(nested).to_source("a();\r\n\tb();"),
        "\r\n\t\ta();\r\n\t\t\tb();\r\n\t"
    );
    assert_eq!(body("  fn f() {\n  }").to_source("a();"), "\n    a();\n  ");
}

#[test]
fn existing_and_new_multiline_literals_and_comments_keep_their_contents() {
    let source = "    fn f() {\n        let old = r##\"line one\n          meaningful\n\"##;\n        /* outer\n         *  doc\n         */\n        call();\n    }";
    let view = body(source);
    let expected = "let old = r##\"line one\n          meaningful\n\"##;\n/* outer\n         *  doc\n         */\ncall();";
    assert_eq!(view.text(), expected);
    let new_literal = "let new = cr#\"hi\n   new value\n\"#;";
    assert_eq!(
        view.to_source(&expected.replace("call();", new_literal)),
        source[view.interior()].replace("call();", new_literal)
    );
}

#[test]
fn preserves_framing_whitespace_blank_lines_and_original_mixed_endings() {
    let raw = "fn f() { \r\n\tfirst();\n\t\n\tsecond();\r\n\tthird();\r\n}";
    let view = body(raw);
    assert_eq!(view.text(), "first();\n\t\nsecond();\r\nthird();");
    assert_eq!(view.to_source(view.text()), &raw[view.interior()]);
    let changed = view.to_source(&format!("start();\n{}", view.text()));
    assert_eq!(
        changed,
        " \r\n\tstart();\n\tfirst();\n\t\n\tsecond();\r\n\tthird();\r\n"
    );
}

#[test]
fn distant_edits_preserve_every_byte_of_a_middle_mixed_ending_literal() {
    let source = "fn f() {\n    first();\n    let text = r#\"first\r\n  repeated\n  repeated\r\nlast\"#;\n    old();\n}";
    let view = body(source);
    let edited = format!("added();\n{}", view.text().replace("old();", "changed();"));
    assert_eq!(
        view.to_source(&edited),
        source[view.interior()]
            .replace("first();", "added();\n    first();")
            .replace("old();", "changed();")
    );
}

#[test]
fn rejects_missing_or_mismatched_reviewed_delimiters() {
    for range in [0..0, 1..1, 1..50] {
        assert!(BodyText::from_source(b"()", range).is_none());
    }
    assert!(BodyText::from_source(b"{\xff}", 1..2).is_none());
}
