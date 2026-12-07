use std::fs;

use super::{Project, TestResult, action, successful};

#[test]
fn deleting_the_first_numbered_item_shifts_both_surviving_references_once() -> TestResult {
    use ardent_core::config::Config;
    use ardent_core::view::{FieldValue, Reference, Status, ViewFile};

    let project = Project::new()?;
    let file = "list.md";
    let config_file = ".ardent/config.yaml";
    let view_file = ".ardent/views/README.md/cross-references.yaml";
    let [first, second, third] = [1, 2, 3].map(|i| format!("list.md#list.1/item.{i}"));
    project.write(file, "1. Same\n1. Same\n1. Same\n")?;
    project.write(config_file, &format!(
        "schema: 1\nformats: {{markdown: {{}}}}\ntag-definitions:\n  review:\n    color: '#334455'\n    properties: {{second: reference, third: reference}}\n    fields: {{review.second: '@[{second}]', review.third: '@[{third}]'}}\n"
    ))?;
    project.write(view_file, &format!(
        "schema: 1\nentries:\n- anchor: {{path: 'README.md#Readme', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{note: 'second @[{second}]; third @[{third}]'}}\n"
    ))?;
    let check = |second_target: &str, third_target: &str| -> TestResult {
        let config = Config::from_yaml(&fs::read_to_string(project.path(config_file))?)?;
        let view = ViewFile::from_yaml(&fs::read_to_string(project.path(view_file))?)?;
        for (field, target) in [
            ("review.second", second_target),
            ("review.third", third_target),
        ] {
            assert_eq!(
                config.tag_definitions.tag_property_value("review", field),
                Some(format!("@[{target}]"))
            );
        }
        let entry = &view.entries[0];
        assert_eq!(
            entry.fields["note"],
            FieldValue::Text(format!(
                "second @[{second_target}]; third @[{third_target}]"
            ))
        );
        for refs in [&config.refs, &entry.refs] {
            assert_eq!(refs.len(), 2);
            let confirmed = |r: &Reference| r.status == Status::Confirmed;
            assert!(refs.iter().all(confirmed));
            assert!(refs.iter().any(|r| r.path == second_target));
            assert!(refs.iter().any(|r| r.path == third_target));
            assert_eq!(refs[0].fingerprint, refs[1].fingerprint);
        }
        Ok(())
    };
    project.sync()?.assert_success();
    check(&second, &third)?;
    successful(action(&project, &["run", &first, "delete-node"])?)?;
    assert_eq!(
        fs::read_to_string(project.path(file))?,
        "1. Same\n1. Same\n"
    );
    check(&first, &second)?;
    project.sync()?.assert_success();
    check(&first, &second)?;
    project.sync()?.assert_success();
    check(&first, &second)
}

#[test]
fn repeated_deletions_keep_orphans_distinct_from_each_other_and_from_the_survivor() -> TestResult {
    use ardent_core::config::Config;
    use ardent_core::view::{FieldValue, Status, ViewFile, deleted_original_path};

    let project = Project::new()?;
    let first = "list.md#list.1/item.1";
    let second = "list.md#list.1/item.2";
    let third = "list.md#list.1/item.3";
    let config_file = ".ardent/config.yaml";
    let view_file = ".ardent/views/list.md/notes.yaml";
    project.write("list.md", "- Same\n- Same\n- Same\n")?;
    project.write(config_file, &format!(
        "schema: 1\nformats: {{markdown: {{}}}}\ntag-definitions:\n  review:\n    color: '#334455'\n    properties:\n      target: {{value-type: reference, allowed-values: ['@[{first}]', '@[{second}]', '@[{third}]']}}\n    fields: {{review.target: '@[{first}]'}}\n"
    ))?;
    project.write(view_file, &format!(
        "schema: 1\nentries:\n- anchor: {{path: '{first}', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{note: 'all: @[{first}], @[{second}], @[{third}]'}}\n"
    ))?;
    project.sync()?.assert_success();

    let mut previous_orphans = Vec::new();
    for count in 1..=2 {
        successful(action(&project, &["run", first, "delete-node"])?)?;
        let view = ViewFile::from_yaml(&fs::read_to_string(project.path(view_file))?)?;
        let entry = &view.entries[0];
        let refs = &entry.refs;
        assert_eq!(refs.len(), 3);
        assert_eq!(entry.anchor.link, refs[0]);
        assert!(refs.iter().all(|r| r.fingerprint == refs[0].fingerprint));
        let orphans: Vec<_> = refs[..count].iter().map(|r| r.path.clone()).collect();
        for r in &refs[..count] {
            assert_eq!(r.status, Status::Deleted);
            assert_eq!(deleted_original_path(&r.path), Some(first));
        }
        assert!(orphans.starts_with(&previous_orphans));
        assert!(!previous_orphans.contains(&orphans[count - 1]));
        previous_orphans = orphans;
        for (r, path) in refs[count..].iter().zip([first, second]) {
            assert_eq!(r.status, Status::Confirmed);
            assert_eq!(r.path, path);
        }
        let markers: Vec<_> = refs.iter().map(|r| format!("@[{}]", r.path)).collect();
        assert_eq!(
            entry.fields["note"],
            FieldValue::Text(format!("all: {}", markers.join(", ")))
        );
        let config = Config::from_yaml(&fs::read_to_string(project.path(config_file))?)?;
        let target = config
            .tag_definitions
            .property_definition("review.target")
            .ok_or("missing review.target")?;
        assert_eq!(
            target.allowed_values,
            Some(markers.iter().cloned().map(FieldValue::Text).collect())
        );
        assert_eq!(
            config
                .tag_definitions
                .tag_property_value("review", "review.target")
                .as_ref(),
            markers.first()
        );
        assert_eq!(config.refs.len(), refs.len());
        assert!(refs.iter().all(|r| config.refs.contains(r)));
        let saved_config = fs::read(project.path(config_file))?;
        let saved_view = fs::read(project.path(view_file))?;
        fs::remove_dir_all(project.path(".ardent/cache"))?;
        project.sync()?.assert_success();
        assert_eq!(fs::read(project.path(config_file))?, saved_config);
        assert_eq!(fs::read(project.path(view_file))?, saved_view);
    }
    Ok(())
}

#[test]
fn deletion_captures_unsynced_markers_to_descendants_without_any_sibling_renumbering() -> TestResult
{
    use ardent_core::config::Config;
    use ardent_core::structure::Structure;
    use ardent_core::view::{FieldValue, Status, ViewFile, deleted_original_path};

    let project = Project::new()?;
    project.write("people.md", "# Team\n\n## Ada\n\nPerson.\n")?;
    project.sync()?.assert_success();
    let target = "people.md#Team/Ada";
    let outline = Structure::from_yaml(&project.structure("people.md")?)?.outline;
    let original = outline
        .nodes
        .iter()
        .find(|n| n.path == target)
        .ok_or("missing Ada")?;
    let config_file = ".ardent/config.yaml";
    let view_file = ".ardent/views/README.md/review.yaml";
    project.write(config_file, &format!(
        "schema: 1\nformats: {{markdown: {{}}}}\ntag-definitions:\n  review:\n    color: '#334455'\n    properties: {{reviewer: reference}}\n    fields: {{review.reviewer: '@[{target}]'}}\n"
    ))?;
    project.write(view_file, &format!(
        "schema: 1\nentries:\n- anchor: {{path: 'README.md#Readme', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{note: 'ask @[{target}]'}}\n"
    ))?;
    successful(action(&project, &["run", "people.md#Team", "delete-node"])?)?;
    assert_eq!(fs::read(project.path("people.md"))?, b"");
    let config = Config::from_yaml(&fs::read_to_string(project.path(config_file))?)?;
    let view = ViewFile::from_yaml(&fs::read_to_string(project.path(view_file))?)?;
    let entry = &view.entries[0];
    assert_eq!(config.refs, entry.refs);
    let [retired] = config.refs.as_slice() else {
        return Err("expected one deleted reference".into());
    };
    assert_eq!(retired.fingerprint, original.fingerprint);
    assert_eq!(retired.status, Status::Deleted);
    assert_eq!(deleted_original_path(&retired.path), Some(target));
    let marker = format!("@[{}]", retired.path);
    assert_eq!(
        entry.fields["note"],
        FieldValue::Text(format!("ask {marker}"))
    );
    assert_eq!(
        config
            .tag_definitions
            .tag_property_value("review", "review.reviewer"),
        Some(marker)
    );
    Ok(())
}

#[test]
fn deletion_keeps_marker_shaped_fixed_strings_and_retires_actual_references() -> TestResult {
    use ardent_core::view::{FieldValue, Status, ViewFile, deleted_original_path};

    let project = Project::new()?;
    let literal = "@[people.md#Team/Bea]";
    let target = "people.md#Team/Ada";
    let view_path = ".ardent/views/README.md/@tags.yaml";
    project.write(
        "people.md",
        "# Team\n\n## Ada\n\nReviewer.\n\n## Bea\n\nAuthor.\n",
    )?;
    project.write(
        ".ardent/config.yaml",
        &format!(
            "schema: 1
formats: {{markdown: {{}}}}
tag-definitions:
  review:
    color: '#334455'
    properties:
      label: {{value-type: string, allowed-values: ['{literal}']}}
"
        ),
    )?;
    project.write(
        view_path,
        &format!(
            "schema: 1
entries:
- anchor: {{path: 'README.md#Readme', fingerprint: '0000000000000000', status: confirmed}}
  properties:
    label: {{value-type: string, allowed-values: ['@[{target}]']}}
    reviewer: reference
    note: string
  fields:
    tags: [review]
    review.label: '{literal}'
    '@self.label': '@[{target}]'
    '@self.reviewer': '@[{target}]'
    '@self.note': 'Ask @[{target}]'
  refs:
    - {{path: 'people.md#Team/Bea', fingerprint: '0000000000000000', status: confirmed}}
"
        ),
    )?;
    project.sync()?.assert_success();
    successful(action(&project, &["run", "people.md#Team", "delete-node"])?)?;
    project.sync()?.assert_success();

    let saved = ViewFile::from_yaml(&fs::read_to_string(project.path(view_path))?)?;
    let entry = &saved.entries[0];
    assert_eq!(
        entry.fields["review.label"],
        FieldValue::Text(literal.into())
    );
    assert_eq!(
        entry.fields["@self.label"],
        FieldValue::Text(format!("@[{target}]"))
    );
    let [retired] = entry.refs.as_slice() else {
        return Err("only the referenced reviewer should have a saved reference".into());
    };
    assert_eq!(retired.status, Status::Deleted);
    assert_eq!(deleted_original_path(&retired.path), Some(target));
    let marker = format!("@[{}]", retired.path);
    assert_eq!(
        entry.fields["@self.note"],
        FieldValue::Text(format!("Ask {marker}"))
    );
    assert_eq!(entry.fields["@self.reviewer"], FieldValue::Text(marker));
    Ok(())
}
