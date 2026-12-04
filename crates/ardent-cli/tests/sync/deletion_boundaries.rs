use super::{Project, TestResult, action, fs, successful};

#[test]
fn quoted_list_peers_keep_their_markers_after_deletion() -> TestResult {
    let project = Project::new()?;
    for (before, item, after) in [
        (">- first\r\n> - second\r\n", 1, ">\r\n> - second\r\n"),
        (
            "> - first\n>- middle\n> - last\n",
            2,
            "> - first\n>\n> - last\n",
        ),
    ] {
        project.write("guide.md", before)?;
        let parent = "guide.md#quote.1/list.1";
        assert_eq!(
            successful(action(
                &project,
                &["run", &format!("{parent}/item.{item}"), "delete-node"]
            )?)?,
            parent
        );
        assert_eq!(fs::read(project.path("guide.md"))?, after.as_bytes());
    }
    Ok(())
}

#[test]
fn a_written_where_clause_can_lose_its_only_predicate() -> TestResult {
    let project = Project::new()?;
    let parent = "engine.rs#fn f/where";
    for (before, after) in [
        ("fn f<T>() where T: Copy {}\n", "fn f<T>() where {}\n"),
        ("fn f<T>() where T: Copy, {}\n", "fn f<T>() where {}\n"),
        (
            "fn f<T>()\nwhere\n    T: Copy,\n{}\n",
            "fn f<T>()\nwhere\n{}\n",
        ),
    ] {
        project.write("engine.rs", before)?;
        assert_eq!(
            successful(action(
                &project,
                &["run", &format!("{parent}/T: Copy"), "delete-node"]
            )?)?,
            parent
        );
        assert_eq!(fs::read_to_string(project.path("engine.rs"))?, after);
    }
    Ok(())
}

#[test]
fn removing_a_leading_annotation_preserves_intervening_comments_and_the_owner() -> TestResult {
    let project = Project::new()?;
    for (before, owner, child, after) in [
        (
            "impl S {\n    /// doc\n    fn f() {}\n}\n",
            "impl S/fn f",
            "doc-comment.1",
            "impl S {\n    fn f() {}\n}\n",
        ),
        (
            "impl S {\n    #[inline]\n    /* keep */\n    fn f() {}\n}\n",
            "impl S/fn f",
            "attribute.1",
            "impl S {\n    /* keep */\n    fn f() {}\n}\n",
        ),
        (
            "enum E { A, #[cfg(any())] B }\n",
            "enum E/B",
            "attribute.1",
            "enum E { A,  B }\n",
        ),
    ] {
        project.write("engine.rs", before)?;
        let parent = format!("engine.rs#{owner}");
        assert_eq!(
            successful(action(
                &project,
                &["run", &format!("{parent}/{child}"), "delete-node"]
            )?)?,
            parent
        );
        assert_eq!(fs::read_to_string(project.path("engine.rs"))?, after);
    }
    Ok(())
}
