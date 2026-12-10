use super::*;

fn edit(source: &str, at: u32, value: &str) -> Result<String, String> {
    let bytes = source.as_bytes().to_vec();
    let editors = <Component as content_edits::Guest>::discover(bytes.clone())?;
    let editor = editors
        .iter()
        .find(|edit| edit.node == at)
        .ok_or("missing editor")?;
    let offers = <Component as property_actions::Guest>::edits(bytes.clone(), at)?;
    let [offer] = offers.as_slice() else {
        return Err("expected single property edit".into());
    };
    assert_eq!(offer.property, CONTENT);
    assert_eq!((editor.start, editor.end), (offer.start, offer.end));
    let replacement =
        <Component as property_actions::Guest>::prepare(bytes, at, CONTENT.into(), value.into())?;
    assert_eq!(
        (editor.start, editor.end),
        (replacement.start, replacement.end)
    );
    let mut updated = source.to_owned();
    updated.replace_range(
        editor.start as usize..editor.end as usize,
        std::str::from_utf8(&replacement.bytes).map_err(|e| e.to_string())?,
    );
    let after = <Component as content_edits::Guest>::discover(updated.as_bytes().to_vec())?;
    let saved = after
        .iter()
        .find(|edit| edit.node == at)
        .ok_or("missing saved scalar")?;
    assert_eq!(saved.initial, value);
    let end = saved.start as usize + replacement.bytes.len();
    assert!(
        saved.end as usize == end
            || (end == updated.len()
                && matches!(
                    updated.get(saved.end as usize..end),
                    Some("\n" | "\r" | "\r\n")
                ))
    );
    Ok(updated)
}

#[test]
fn offers_only_written_values_of_entries_and_items() -> Result<(), String> {
    let source = b"services:\n  - port: 8080 # public\n    id: &svc 'api'\n    alias: *svc\nempty: []\nmissing:\nitems: [null, '']\n";
    let editors = <Component as content_edits::Guest>::discover(source.to_vec())?;
    assert_eq!(
        editors
            .iter()
            .map(|e| (e.node, e.initial.as_str()))
            .collect::<Vec<_>>(),
        [(2, "8080"), (3, "api"), (8, "null"), (9, "")]
    );
    let group = <Component as editable_properties::Guest>::discover(source.to_vec())?;
    assert_eq!(
        group.iter().map(|g| g.node).collect::<Vec<_>>(),
        [2, 3, 8, 9]
    );
    for blocked in [0, 1, 4, 5, 6, 7] {
        assert!(
            <Component as property_actions::Guest>::prepare(
                source.to_vec(),
                blocked,
                CONTENT.into(),
                "x".into()
            )
            .is_err()
        );
    }
    let original = std::str::from_utf8(source).map_err(|e| e.to_string())?;
    assert_eq!(edit(original, 2, "9090")?, original.replace("8080", "9090"));
    assert_eq!(
        edit(original, 3, "it's api")?,
        original.replace("'api'", "'it''s api'")
    );
    Ok(())
}

#[test]
fn scalar_edits_keep_syntax_and_round_trip_through_the_parser() -> Result<(), String> {
    for (source, value, expected) in [
        (
            "{name: \"api\", port: 80}\n",
            "a\"b\\c",
            "{name: \"a\\\"b\\\\c\", port: 80}\n",
        ),
        ("[simple, other]\n", "[a, b]", "[\"[a, b]\", other]\n"),
        ("value: ok # keep this\n", "", "value: \"\" # keep this\n"),
        (
            "k: 'simple'\r\n",
            "first\nsecond",
            "k: 'first\r\n\r\n  second'\r\n",
        ),
        ("k: \"old\"\n", "a\u{7f}b", "k: \"a\\u007fb\"\n"),
        (
            "k: |-\r    old\rnext: ok\r",
            "one\ntwo",
            "k: |-\r    one\r    two\rnext: ok\r",
        ),
        ("k: simple\n", "x: y", "k: \"x: y\"\n"),
        (
            "k: !!str &anchor 'old' # keep\n",
            "new",
            "k: !!str &anchor 'new' # keep\n",
        ),
        ("port: \"8080\"\r\n", "0909", "port: \"0909\"\r\n"),
        ("name: \"\\u0061pi\"\n", "api", "name: \"\\u0061pi\"\n"),
        (
            "k: |2- # keep\r\n  old\r\nnext: ok\r\n",
            "new\nmore",
            "k: |2- # keep\r\n  new\r\n  more\r\nnext: ok\r\n",
        ),
        (
            "k: > # keep\n  old\nnext: ok\n",
            "two\nlines\n",
            "k: > # keep\n  two\n\n  lines\nnext: ok\n",
        ),
        ("k: |\n  old\nnext: ok\n", "new", "k: |-\n  new\nnext: ok\n"),
        (
            "k: |-\n  old\nnext: ok\n",
            "new\n",
            "k: |\n  new\nnext: ok\n",
        ),
        ("k: |\n  old\nnext: ok\n", "", "k: |-\nnext: ok\n"),
    ] {
        let updated =
            edit(source, 0, value).map_err(|e| format!("{source:?} -> {value:?}: {e}"))?;
        assert_eq!(updated, expected);
    }
    Ok(())
}

#[test]
fn block_values_round_trip_for_each_style_and_separator() -> Result<(), String> {
    for style in ["|", ">", "|-", ">-", "|+", ">+", "|2-", ">2+"] {
        for end in ["", "\n", "\nnext: keep\n"] {
            let source = format!("k: {style} # retain\n  previous{end}");
            for value in [
                "", "\n", "\n\n", "a", "a\n", "a\n\n", "a\nb", "a\n\nb", "\na", "  a", "a\n  b",
                "  a\n b",
            ] {
                edit(&source, 0, value).map_err(|e| format!("{source:?} -> {value:?}: {e}"))?;
            }
        }
    }
    Ok(())
}
