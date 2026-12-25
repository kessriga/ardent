use super::{
    ActionId, ActionPreview, Plan, PreviewRequest, Project, format_project, fs, io, json,
    structure, sync,
};
use std::collections::BTreeMap;
use std::path::Path;

const OLD: &str = "notes.md#Plan";
const NEW: &str = "notes.md#Design";
const SOURCE: &[u8] = b"# Plan\n## Child\n";
const CONFIG: &str = ".ardent/config.yaml";
const TAGS: &str = ".ardent/views/notes.md/@tags.yaml";
const LINKS: &str = ".ardent/views/other.md/links.yaml";

fn request() -> PreviewRequest {
    PreviewRequest {
        verb: ActionId::SetProperty,
        arguments: vec!["name".into(), "Design".into()],
        initialization: vec![],
        scope: None,
    }
}

fn fixture() -> io::Result<(tempfile::TempDir, Project)> {
    let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
    let root = dir.path();
    let other = b"# Index\n# Neighbor\n";
    fs::write(root.join("other.md"), other)?;
    let fingerprint = |file, bytes: &[u8]| -> io::Result<String> {
        Ok(project.agent_outline(file, bytes, &|| true)?.0.nodes[1]
            .fingerprint
            .clone())
    };
    fs::write(
        root.join(CONFIG),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      priority: integer
      label: {type: string, allowed-values: ['@[notes.md#Plan]']}
      target: reference
    fields: {review.target: '@[notes.md#Plan/Child]'}
"#,
    )?;
    for (name, file, bytes, path, id, fields) in [
        (
            TAGS,
            "notes.md",
            SOURCE,
            OLD,
            "4k2m9qx7tb",
            "tags: [review], review.priority: 3, review.label: '@[notes.md#Plan]'",
        ),
        (
            LINKS,
            "other.md",
            other.as_slice(),
            "other.md#Index",
            "5k2m9qx7tb",
            "note: 'See @[notes.md#Plan]'",
        ),
    ] {
        fs::create_dir_all(root.join(name).parent().expect("view directory"))?;
        let fp = fingerprint(file, bytes)?;
        fs::write(
            root.join(name),
            format!(
                "schema: 1\nentries:\n- id: {id}\n  created: 2026-11-29T08:00:00Z\n  anchor: {{path: '{path}', fingerprint: '{fp}', status: confirmed}}\n  fields: {{{fields}}}\n"
            ),
        )?;
    }
    Ok((dir, project))
}

fn snapshot(root: &Path) -> io::Result<Vec<String>> {
    ["notes.md", CONFIG, TAGS, LINKS]
        .map(|file| fs::read_to_string(root.join(file)))
        .into_iter()
        .collect()
}

fn resync(root: &Path) -> io::Result<()> {
    let report = sync::run(root).map_err(|error| io::Error::other(error.to_string()))?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    Ok(())
}

#[test]
fn direct_and_reviewed_publish_the_same_heading_and_incoming_references() -> io::Result<()> {
    let mut outcomes = Vec::new();
    for reviewed in [false, true] {
        let (dir, project) = fixture()?;
        let root = dir.path();
        resync(root)?;
        let before = snapshot(root)?;
        let mut selected = project.select(OLD, None, None)?;
        let ActionPreview::Complete {
            node_path,
            notes,
            digest,
            replacements,
            ..
        } = selected.public_preview(OLD, &request(), &|| true)?
        else {
            return Err(io::Error::other("expected a complete heading rename"));
        };
        assert_eq!(node_path, NEW);
        assert_eq!(replacements.len(), 1);
        for effect in [
            NEW,
            "review.priority",
            "3",
            "review",
            "other.md#Index",
            "links.yaml",
            "config.yaml",
        ] {
            assert!(
                notes.iter().any(|note| note.contains(effect)),
                "{effect} missing from {notes:?}"
            );
        }
        assert!(selected.preview_action(OLD, &request(), &|| false).is_err());
        selected.finish_review()?;
        assert_eq!(snapshot(root)?, before);
        resync(root)?;
        let plan = serde_json::from_value::<Plan>(json!({"steps":[
            {"reason":"Rename heading","verb":"set-property","target":{"node_path":OLD},"arguments":["name","Design"]}
        ]}))?;
        let mut observed = BTreeMap::from([("notes.md".into(), structure::content_hash(SOURCE))]);
        let plan = plan.review(&project, &mut observed, &|| true)?;
        for note in notes {
            assert!(plan.review_steps()[0].details.contains(&note));
        }
        let selected = project.select(OLD, None, None)?;
        let (result, _, _) = selected.commit(&project, |selected| {
            if reviewed {
                selected.confirmed_action(OLD, &request(), &digest, &|| true)
            } else {
                selected
                    .preview_action(OLD, &request(), &|| true)?
                    .require_complete()
            }
        })?;
        assert_eq!(result.node_path, NEW);
        assert!(result.refresh_error.is_none(), "{:?}", result.refresh_error);
        let after = snapshot(root)?;
        assert_eq!(after[0], "# Design\n## Child\n");
        assert!(after[1].contains("notes.md#Design/Child"));
        for value in ["4k2m9qx7tb", NEW, "@[notes.md#Plan]", "review.priority: 3"] {
            assert!(after[2].contains(value), "{}", after[2]);
        }
        assert!(after[3].contains("5k2m9qx7tb") && after[3].contains(NEW));
        assert!(
            project
                .select(NEW, None, None)?
                .confirmed_action(NEW, &request(), &digest, &|| true)
                .is_err()
        );
        fs::remove_dir_all(root.join(".ardent/cache"))?;
        resync(root)?;
        let index = fs::read_to_string(root.join(".ardent/cache/backlinks.yaml"))?;
        let links: serde_json::Value =
            ardent_core::yaml::read(&index, 1).map_err(io::Error::other)?;
        assert!(
            links["targets"][NEW]
                .as_array()
                .is_some_and(|links| links.iter().any(|link| link["file"] == "other.md"
                    && link["view"] == "links"
                    && link["link"] == "ref")),
            "{index}"
        );
        assert_eq!(snapshot(root)?, after);
        outcomes.push(after);
    }
    assert_eq!(outcomes[0], outcomes[1]);
    Ok(())
}

fn attempt(
    project: &Project,
    reviewed: bool,
    after_prepare: impl FnOnce(&mut sync::actions::PreparedEdit) -> io::Result<()>,
) -> io::Result<()> {
    let mut selected = project.select(OLD, None, None)?;
    let digest = if reviewed {
        let ActionPreview::Complete { digest, .. } =
            selected.public_preview(OLD, &request(), &|| true)?
        else {
            return Err(io::Error::other("missing review"));
        };
        Some(digest)
    } else {
        None
    };
    let (result, _, _) = selected.commit(project, |selected| {
        let mut edit = if let Some(digest) = digest {
            selected.confirmed_action(OLD, &request(), &digest, &|| true)?
        } else {
            selected
                .preview_action(OLD, &request(), &|| true)?
                .require_complete()?
        };
        after_prepare(&mut edit)?;
        Ok(edit)
    })?;
    assert_eq!(result.node_path, NEW);
    assert!(result.refresh_error.is_none(), "{:?}", result.refresh_error);
    Ok(())
}

fn settled(root: &Path) -> io::Result<()> {
    sync::creation_store::require_settled(root)?;
    assert!(!root.join(".ardent/.pending-reorder.yaml").exists());
    for _ in 0..2 {
        resync(root)?;
        assert_eq!(fs::read(root.join("notes.md"))?, SOURCE);
    }
    Ok(())
}

#[test]
fn rejects_stale_replacements_and_new_incoming_references_but_keeps_unrelated_edits()
-> io::Result<()> {
    for reviewed in [false, true] {
        let (dir, project) = fixture()?;
        let root = dir.path();
        resync(root)?;
        for path in [TAGS, LINKS, CONFIG, ".ardent/views/other.md/more.yaml"] {
            let location = root.join(path);
            let original = fs::read_to_string(&location).ok();
            let text = if let Some(before) = &original {
                format!("{before}\n# another editor\n")
            } else {
                fs::read_to_string(root.join(LINKS))?.replace("5k2m9qx7tb", "6k2m9qx7tb")
            };
            let mut external = Vec::new();
            let err = attempt(&project, reviewed, |_| {
                fs::write(&location, &text)?;
                external = snapshot(root)?;
                Ok(())
            })
            .expect_err("the replacement set changed");
            assert!(
                err.to_string()
                    .contains(location.file_name().expect("file").to_str().expect("utf8")),
                "{err}"
            );
            assert_eq!(snapshot(root)?, external);
            assert_eq!(fs::read_to_string(&location)?, text);
            settled(root)?;
            match original {
                Some(bytes) => fs::write(&location, bytes)?,
                None => fs::remove_file(&location)?,
            }
        }
        let external = root.join(".ardent/views/other.md/unrelated.yaml");
        attempt(&project, reviewed, |_| {
            fs::write(&external, "schema: 1\nentries: []\n")
        })?;
        assert_eq!(fs::read(root.join("notes.md"))?, b"# Design\n## Child\n");
    }
    Ok(())
}

#[test]
fn closing_window_discards_the_staged_receipt_and_a_different_candidate_cannot_publish()
-> io::Result<()> {
    use ardent_eval::predicates::TEST_CLOCK;
    for reviewed in [false, true] {
        let (dir, project) = fixture()?;
        let root = dir.path();
        let config = fs::read_to_string(root.join(CONFIG))?
            + r#"tag-extensions:
  markdown.heading:
    preconditions:
      set-property:
        - name: window
          formula: 'now < "2026-12-18T00:00:00+00:00"'
          message: Rename window closed
"#;
        fs::write(root.join(CONFIG), config)?;
        resync(root)?;
        for expired in [true, false] {
            let before = snapshot(root)?;
            TEST_CLOCK.set(Some(
                "2026-12-17T23:59:59+00:00[UTC]".parse().expect("before"),
            ));
            let result = attempt(&project, reviewed, |edit| {
                if expired {
                    TEST_CLOCK.set(Some(
                        "2026-12-18T00:00:00+00:00[UTC]".parse().expect("deadline"),
                    ));
                } else {
                    edit.bytes.push(b'!');
                }
                Ok(())
            });
            TEST_CLOCK.set(None);
            let error = result.expect_err("the last check must reject");
            let expected = if expired {
                "Rename window closed"
            } else {
                "Staged files"
            };
            assert!(error.to_string().contains(expected), "{error}");
            assert_eq!(snapshot(root)?, before);
            settled(root)?;
        }
    }
    Ok(())
}

#[test]
fn command_checks_only_changed_owners_and_direct_edits_can_repair_in_steps() -> io::Result<()> {
    for (name, owner) in [
        ("Plan", OLD),
        ("Index", "other.md#Index"),
        ("Child", "notes.md#Plan/Child"),
        ("Neighbor", ""),
    ] {
        let (dir, project) = fixture()?;
        let root = dir.path();
        let config = fs::read_to_string(root.join(CONFIG))?
            + &format!(
                r#"tag-extensions:
  markdown.heading:
    invariants:
      - {{name: title, formula: 'node.name != "{name}"', message: Change the title}}
"#
            );
        fs::write(root.join(CONFIG), config)?;
        let mut selection = project.select(OLD, None, None)?;
        let direct = selection
            .preview_action(OLD, &request(), &|| true)?
            .require_complete()?;
        let command = selection.test_heading_command(OLD, "Design");
        if owner.is_empty() {
            assert_ne!(command?.candidate_digest(), direct.candidate_digest());
        } else {
            let error = command.err().expect("invalid owner");
            assert!(
                error.to_string().contains(owner) && error.to_string().contains("Change the title"),
                "{error}"
            );
        }
        selection.finish_review()?;
        attempt(&project, true, |_| Ok(()))?;
    }
    Ok(())
}

#[test]
fn invalid_declaration_blocks_the_command_but_not_property_editing() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let root = dir.path();
    let config = fs::read_to_string(root.join(CONFIG))?.replace(
        "    properties:",
        r#"    invariants:
      - {name: ready, formula: 'type(entity) != ardent.Tag', message: Review is not ready}
    properties:"#,
    );
    fs::write(root.join(CONFIG), config)?;
    let mut selected = project.select(OLD, None, None)?;
    let error = selected
        .test_heading_command(OLD, "Design")
        .err()
        .expect("invalid declaration owner");
    assert!(
        error.to_string().contains("#review") && error.to_string().contains("Review is not ready"),
        "{error}"
    );
    selected.finish_review()?;
    attempt(&project, false, |_| Ok(()))
}

#[test]
fn actual_reference_reads_and_skipped_rule_branches() -> io::Result<()> {
    for reviewed in [false, true] {
        let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
        let root = dir.path();
        for file in ["a.md", "unused.md"] {
            fs::write(root.join(file), "# Target\n")?;
        }
        fs::write(
            root.join(CONFIG),
            r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      link: {type: reference, formula: '"@[a.md#Target]"'}
      unused: {type: reference, formula: '"@[unused.md#Target]"'}
      ready: {type: boolean, formula: 'has(entity.properties.link)'}
    preconditions:
      set-property:
        - {name: active, formula: 'entity.properties.ready || (false && has(entity.properties.unused))', message: Need a live target}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
        )?;
        for changed in ["a.md", "unused.md"] {
            let result = attempt(&project, reviewed, |edit| {
                let observed = edit
                    .references()
                    .expect("reference observations")
                    .observations()
                    .map(|(file, _)| file)
                    .collect::<Vec<_>>();
                assert_eq!(observed, ["a.md"]);
                fs::write(root.join(changed), "# Gone\n")
            });
            if changed == "a.md" {
                assert!(result.is_err());
                assert_eq!(fs::read(root.join("notes.md"))?, SOURCE);
                fs::write(root.join(changed), "# Target\n")?;
            } else {
                result?;
            }
        }
    }
    Ok(())
}

#[test]
fn current_priority_controls_the_rule_and_independent_errors_are_repairable() -> io::Result<()> {
    for reviewed in [false, true] {
        let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
        let root = dir.path();
        let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      priority: integer
      score: {type: integer, formula: '10 / (size(node.name) - 4)'}
      summary: {type: string, formula: 'node.name == "Design" ? null : "OK"'}
    fields: {review.priority: 3}
    requires: [review.summary]
    invariants:
      - {name: ready, formula: 'type(entity) == ardent.Tag || node.name == "Final"', message: Still pending}
    preconditions:
      set-property:
        - {name: sufficient, formula: 'entity.properties.priority >= 3', message: Priority too low}
tag-extensions:
  markdown.heading: {tags: [review]}
"#;
        for value in [2, 4] {
            fs::write(root.join(CONFIG), config)?;
            let changed = config.replace("priority: 3", &format!("priority: {value}"));
            let result = attempt(&project, reviewed, |edit| {
                assert!(
                    edit.review_notes()?
                        .iter()
                        .any(|note| note.contains("summary")),
                    "{:?}",
                    edit.review_notes()?
                );
                fs::write(root.join(CONFIG), &changed)
            });
            assert_eq!(fs::read_to_string(root.join(CONFIG))?, changed);
            if value == 2 {
                let error = result.expect_err("priority is now below 3");
                assert!(error.to_string().contains("Priority too low"), "{error}");
                settled(root)?;
            } else {
                result?;
                let report =
                    sync::run(root).map_err(|error| io::Error::other(error.to_string()))?;
                assert!(
                    report
                        .warnings
                        .iter()
                        .any(|w| w.contains(NEW) && w.contains("summary")),
                    "{:?}",
                    report.warnings
                );
                assert!(
                    report
                        .warnings
                        .iter()
                        .any(|w| w.contains(NEW) && w.contains("Still pending"))
                );
                assert!(
                    !report
                        .warnings
                        .iter()
                        .any(|w| w.contains(NEW) && w.contains("review.score"))
                );
            }
        }
    }
    Ok(())
}

#[test]
fn new_restrictions_and_lost_support_stop_an_edit_of_a_previously_unassigned_heading()
-> io::Result<()> {
    for reviewed in [false, true] {
        for change in ["tags", "provider", "policy", "source"] {
            let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
            let root = dir.path();
            let fingerprint = project.agent_outline("notes.md", SOURCE, &|| true)?.0.nodes[1]
                .fingerprint
                .clone();
            let (file, replacement) = match change {
                "tags" => {
                    fs::create_dir_all(root.join(".ardent/views/notes.md"))?;
                    (
                        TAGS,
                        format!(
                            "schema: 1\nentries:\n- anchor: {{path: '{OLD}', fingerprint: '{fingerprint}', status: confirmed}}\n  fields: {{disabled-actions: ['set-property system.root.name']}}\n"
                        ),
                    )
                }
                "provider" => (CONFIG, "schema: 1\nformats: {}\n".into()),
                "policy" => (
                    CONFIG,
                    r#"schema: 1
formats: {markdown: {}}
tag-extensions:
  markdown.heading:
    preconditions:
      set-property:
        - {name: deny, formula: 'false', message: Review first}
"#
                    .into(),
                ),
                _ => ("notes.md", "# External\n".into()),
            };
            let result = attempt(&project, reviewed, |_| {
                fs::write(root.join(file), &replacement)
            });
            assert!(result.is_err(), "{change}");
            assert_eq!(fs::read_to_string(root.join(file))?, replacement);
            assert!(!root.join(".ardent/.pending-reorder.yaml").exists());
            if file != "notes.md" {
                assert_eq!(fs::read(root.join("notes.md"))?, SOURCE);
            }
            if change == "provider" {
                fs::write(root.join(CONFIG), "schema: 1\nformats: {markdown: {}}\n")?;
            }
            resync(root)?;
            resync(root)?;
            assert!(!fs::read_to_string(root.join("notes.md"))?.contains("Design"));
        }
    }
    Ok(())
}

#[test]
fn approval_expires_when_an_unrelated_field_in_a_rewritten_view_changes() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let root = dir.path();
    let mut selected = project.select(OLD, None, None)?;
    let ActionPreview::Complete { digest, .. } =
        selected.public_preview(OLD, &request(), &|| true)?
    else {
        return Err(io::Error::other("missing review"));
    };
    selected.finish_review()?;
    let external = fs::read_to_string(root.join(LINKS))?.replace("See ", "See also ");
    fs::write(root.join(LINKS), &external)?;
    let selected = project.select(OLD, None, None)?;
    let error = selected
        .commit(&project, |selected| {
            selected.confirmed_action(OLD, &request(), &digest, &|| true)
        })
        .expect_err("the incoming link file changed");
    assert!(error.to_string().contains("links.yaml"), "{error}");
    assert_eq!(fs::read_to_string(root.join(LINKS))?, external);
    settled(root)
}

#[test]
fn sync_finishes_a_committed_rename_once_after_expiry_and_preserves_a_new_conflict()
-> io::Result<()> {
    use ardent_eval::predicates::TEST_CLOCK;
    for conflict in [false, true] {
        let (dir, project) = fixture()?;
        let root = dir.path();
        let config = fs::read_to_string(root.join(CONFIG))?
            + r#"tag-extensions:
  markdown.heading:
    preconditions:
      set-property:
        - {name: window, formula: 'now < "2026-12-18T00:00:00+00:00"', message: Window closed}
"#;
        fs::write(root.join(CONFIG), config)?;
        resync(root)?;
        let before = snapshot(root)?;
        let selected = project.select(OLD, None, None)?;
        TEST_CLOCK.set(Some(
            "2026-12-17T23:59:59+00:00[UTC]".parse().expect("before"),
        ));
        let result = selected.commit(&project, |selected| {
            let edit = selected
                .preview_action(OLD, &request(), &|| true)?
                .require_complete()?;
            sync::actions::INTERRUPT_AFTER_SOURCE.set(true);
            Ok(edit)
        });
        TEST_CLOCK.set(None);
        let (created, _, _) = result?;
        assert_eq!(created.node_path, NEW);
        assert!(created.refresh_error.is_some());
        let pending = root.join(".ardent/.pending-reorder.yaml");
        assert!(fs::read_to_string(&pending)?.contains("schema: 1"));
        assert_eq!(fs::read_to_string(root.join(TAGS))?, before[2]);
        let committed = fs::read(root.join("notes.md"))?;
        assert_eq!(committed, b"# Design\n## Child\n");
        if conflict {
            let edit = format!("{}\n# External\n", before[3]);
            fs::write(root.join(LINKS), &edit)?;
            let message = match sync::run(root) {
                Err(error) => error.to_string(),
                Ok(report) => report.errors.join(" "),
            };
            assert!(message.contains("links.yaml"), "{message}");
            assert!(pending.exists());
            assert_eq!(fs::read_to_string(root.join(LINKS))?, edit);
            fs::write(root.join(LINKS), &before[3])?;
        }
        TEST_CLOCK.set(Some(
            "2026-12-18T00:00:00+00:00[UTC]".parse().expect("expiry"),
        ));
        let result = resync(root);
        TEST_CLOCK.set(None);
        result?;
        assert!(!pending.exists());
        let finished = snapshot(root)?;
        assert!(finished.iter().skip(1).all(|text| text.contains(NEW)));
        resync(root)?;
        assert_eq!(snapshot(root)?, finished);
        assert_eq!(fs::read(root.join("notes.md"))?, committed);
    }
    Ok(())
}

#[test]
fn a_stale_structure_does_not_decide_whether_an_assignment_still_has_an_owner() -> io::Result<()> {
    for reviewed in [false, true] {
        let source = b"# Plan\n\noriginal body\n";
        let (dir, project) = format_project("markdown", "notes.md", source)?;
        let root = dir.path();
        let other = root.join("other.md");
        let body = "# Existing\n\noriginal body\n";
        fs::write(&other, body)?;
        fs::write(
            root.join(CONFIG),
            "schema: 1\nformats: {markdown: {}}\ntag-definitions: {review: {}}\n",
        )?;
        let fp = &project.agent_outline("notes.md", source, &|| true)?.0.nodes[1].fingerprint;
        let view = root.join(".ardent/views/other.md/@tags.yaml");
        fs::create_dir_all(view.parent().expect("view directory"))?;
        fs::write(
            &view,
            format!(
                "schema: 1\nentries:\n- anchor: {{path: 'other.md#Existing', fingerprint: '{fp}', status: confirmed}}\n  fields: {{tags: [review]}}\n"
            ),
        )?;
        let saved = fs::read(&view)?;
        let error = attempt(&project, reviewed, |_| {
            fs::write(&other, "# Gone\n\nchanged\n")
        })
        .expect_err("owner disappeared");
        assert!(error.to_string().contains("tag assignment"), "{error}");
        assert_eq!(fs::read(&view)?, saved);
        assert_eq!(fs::read(root.join("notes.md"))?, source);
        fs::write(&other, body)?;
        attempt(&project, reviewed, |_| {
            fs::write(&other, format!("{body}\n# Elsewhere\n"))
        })?;
    }
    Ok(())
}

#[test]
fn command_rechecks_the_reference_owner_before_the_source_exchange() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let root = dir.path();
    let config = fs::read_to_string(root.join(CONFIG))?
        + r#"tag-extensions:
  markdown.heading:
    invariants:
      - {name: valid, formula: 'node.name != "Index" || size(children) == 0', message: Index must be empty}
"#;
    fs::write(root.join(CONFIG), config)?;
    let selected = project.select(OLD, None, None)?;
    let before = snapshot(root)?;
    let error = selected
        .commit(&project, |selected| {
            let edit = selected.test_heading_command(OLD, "Design")?;
            fs::write(root.join("other.md"), "# Index\n## Added\n# Neighbor\n")?;
            Ok(edit)
        })
        .expect_err("the incoming reference owner became invalid");
    assert!(error.to_string().contains("Index must be empty"), "{error}");
    assert_eq!(snapshot(root)?, before);
    settled(root)
}

#[test]
fn a_second_review_uses_the_projected_heading_and_rewritten_references() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let root = dir.path();
    resync(root)?;
    let before = snapshot(root)?;
    let plan = serde_json::from_value::<Plan>(json!({"steps":[
        {"reason":"Rename heading","verb":"set-property","target":{"node_path":OLD},"arguments":["name","Design"]},
        {"reason":"Revise heading","verb":"set-property","target":{"step":1},"arguments":["name","Final"]}
    ]}))?;
    let mut observed = BTreeMap::from([("notes.md".into(), structure::content_hash(SOURCE))]);
    let plan = plan.review(&project, &mut observed, &|| true)?;
    let review = plan.review_steps();
    let notes = &review[1].details;
    assert!(
        notes
            .iter()
            .any(|note| note.contains("notes.md#Design → notes.md#Final"))
    );
    assert!(notes.iter().any(|note| note.contains("links.yaml")));
    assert!(notes.iter().any(|note| note.contains("config.yaml")));
    assert_eq!(snapshot(root)?, before);
    Ok(())
}

#[test]
fn a_valid_command_may_introduce_a_calculation_error() -> io::Result<()> {
    let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
    let root = dir.path();
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      score: {type: integer, formula: '10 / (size(node.name) - 6)'}
      priority: integer
    fields: {review.priority: 3}
    invariants:
      - {name: valid, formula: 'type(entity) != ardent.Tag', message: Independent tag error}
    preconditions:
      set-property:
        - {name: ready, formula: 'entity.properties.priority >= 3', message: Priority too low}
tag-extensions:
  markdown.heading: {tags: [review]}
"#;
    fs::write(root.join(CONFIG), config)?;
    let selected = project.select(OLD, None, None)?;
    let (created, _, _) = selected.commit(&project, |selected| {
        selected.test_heading_command(OLD, "Design")
    })?;
    assert_eq!(created.node_path, NEW);
    assert_eq!(fs::read_to_string(root.join(CONFIG))?, config);
    let mut selected = project.select(NEW, None, None)?;
    let error = selected
        .test_heading_command(NEW, "Good")
        .err()
        .expect("broken optional calculation");
    assert!(error.to_string().contains("review.score"), "{error}");
    selected.finish_review()?;
    project.set_property_at(NEW, None, "system.root.name", "Good")?;
    assert_eq!(
        fs::read_to_string(root.join("notes.md"))?,
        "# Good\n## Child\n"
    );
    Ok(())
}

#[test]
fn an_exchange_of_identical_siblings_invalidates_the_original_positions() -> io::Result<()> {
    for reviewed in [false, true] {
        let source = b"# Plan\n# Plan\n";
        let (dir, project) = format_project("markdown", "notes.md", source)?;
        let root = dir.path();
        let path = "notes.md#Plan.1";
        let views = root.join(".ardent/views/notes.md");
        fs::create_dir_all(&views)?;
        let view = views.join("comments.yaml");
        let text = "schema: 1\nentries:\n- id: 4k2m9qx7tb\n  anchor: {path: 'notes.md#Plan.1', fingerprint: '0000000000000000', status: confirmed}\n  fields: {note: first}\n- id: 5k2m9qx7tb\n  anchor: {path: 'notes.md#Plan.2', fingerprint: '0000000000000000', status: confirmed}\n  fields: {note: second}\n";
        fs::write(&view, text)?;
        resync(root)?;
        let current = fs::read_to_string(&view)?;
        let swapped = current
            .replace("Plan.1", "TEMP")
            .replace("Plan.2", "Plan.1")
            .replace("TEMP", "Plan.2");
        let mut selected = project.select(path, None, None)?;
        let ActionPreview::Complete { digest, .. } =
            selected.public_preview(path, &request(), &|| true)?
        else {
            return Err(io::Error::other("missing review"));
        };
        let result = selected.commit(&project, |selected| {
            let edit = if reviewed {
                selected.confirmed_action(path, &request(), &digest, &|| true)?
            } else {
                selected
                    .preview_action(path, &request(), &|| true)?
                    .require_complete()?
            };
            fs::write(&view, &swapped)?;
            Ok(edit)
        });
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(&view)?, swapped);
        assert_eq!(fs::read(root.join("notes.md"))?, source);
        assert!(!root.join(".ardent/.pending-reorder.yaml").exists());
        resync(root)?;
        resync(root)?;
        assert_eq!(fs::read(root.join("notes.md"))?, source);
        project.set_property_at(path, None, "name", "Design")?;
        let saved = fs::read_to_string(&view)?;
        assert!(
            saved.contains(NEW) && saved.contains(OLD) && !saved.contains("Plan.2"),
            "{saved}"
        );
    }
    Ok(())
}
