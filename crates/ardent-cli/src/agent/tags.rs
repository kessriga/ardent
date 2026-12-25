//! A project tag proposal becomes writable only through the reader's approved plan.
use std::collections::BTreeMap;
use std::io;

use ardent_core::project_tags::{TagDraft, TagHost, TagReview};
use ardent_tui::PlanStep;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::sync::Project;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Creation {
    name: String,
    #[serde(rename = "base")]
    type_tag: Option<String>,
    #[serde(default)]
    fields: Vec<Field>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Field {
    declaration: String,
    value: String,
}

impl Creation {
    fn into_draft(self) -> io::Result<TagDraft> {
        let mut draft = TagDraft::new(self.name);
        if let Some(id) = self.type_tag {
            draft.type_tag = id;
        }
        for field in self.fields {
            if draft
                .fields
                .insert(field.declaration.clone(), field.value)
                .is_some()
            {
                return Err(io::Error::other(format!(
                    "Repeated tag property {}",
                    field.declaration
                )));
            }
        }
        Ok(draft)
    }

    pub(super) fn check(
        self,
        project: &Project,
        revisions: &mut BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Preview> {
        let draft = self.into_draft()?;
        let review = super::observe_preview(revisions, project.review_tag(&draft, active)?)?;
        Ok(Preview { review })
    }
}

pub(super) struct Preview {
    pub(super) review: TagReview,
}

impl Preview {
    pub(super) fn response(&self) -> io::Result<Value> {
        Ok(json!({"complete": self.review.draft()}))
    }

    pub(super) fn step(&self, reason: String) -> PlanStep {
        let draft = self.review.draft();
        PlanStep {
            summary: format!("Create project tag #{}", draft.name),
            reason,
            details: vec![
                format!("target: #{}", draft.name),
                "action: @create-tag".into(),
                format!("base: #{}", draft.type_tag),
            ],
            initialized_type: None,
            moves: Vec::new(),
            replacements: Vec::new(),
            replaces_contents: false,
            arguments: draft.fields.clone().into_iter().collect(),
        }
    }

    pub(super) fn execute(
        self,
        project: &Project,
        observed: &BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<String> {
        if !active() {
            return Err(io::Error::other("Plan execution cancelled"));
        }
        // The host checks the catalog under the same lock as the write.
        super::verify_observations(
            project,
            observed
                .iter()
                .filter(|(file, _)| file.as_str() != super::TAG_CATALOG),
            active,
        )?;
        project.create_tag(&self.review, None, active)?;
        Ok(self.review.draft().name.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{Proposal, Response};
    use ardent_tui::Document;
    use std::fs;

    fn proposal(input: Value) -> io::Result<Creation> {
        let response: Response =
            serde_json::from_value(json!({"reply":{"create_tag":input,"reason":"User request"}}))?;
        let Proposal::CreateTag { create_tag, .. } = response.reply else {
            return Err(io::Error::other("expected a tag proposal"));
        };
        Ok(create_tag)
    }

    #[test]
    fn review_uses_the_same_fields_and_saves_only_the_approved_definition() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let metadata = dir.path().join(".ardent");
        fs::create_dir(&metadata)?;
        let config = metadata.join("config.yaml");
        let before = "schema: 1\ntag-definitions:\n  issue:\n    properties: {severity: {type: integer, required: true}}\n    invariants:\n      - {name: valid, formula: 'entity.properties.severity > 0', message: Positive severity required}\n";
        fs::write(&config, before)?;
        let source = dir.path().join("a.rs");
        fs::write(&source, "fn demo() {}\n")?;
        let project = Project::new(dir.path());
        let observed =
            BTreeMap::from([("a.rs".into(), project.readable_revision("a.rs", &|| true)?)]);
        let check = |input| proposal(input)?.check(&project, &mut BTreeMap::new(), &|| true);
        let property = check(json!({"name":"flag","base":"system.property"}))?.response()?;
        assert_eq!(property["complete"]["name"], "flag");
        let default = json!({"name":"later","base":null,"fields":[]});
        let cancelled = check(default.clone())?;
        let step = cancelled.step("User request".into());
        assert_eq!(
            step.details,
            ["target: #later", "action: @create-tag", "base: #system.tag"]
        );
        assert_eq!(step.reason, "User request");
        drop(cancelled);
        let missing = json!({"name":"bug","base":"issue","fields":[]});
        let preview = check(missing.clone())?.response()?;
        assert_eq!(preview["complete"]["name"], "bug");
        let complete = json!({"name":"bug","base":"issue","fields":[{"declaration":"issue.severity","value":"3"}]});
        let mut invalid = complete.clone();
        invalid["fields"][0]["value"] = json!("0");
        assert!(check(invalid.clone()).is_ok());
        invalid["fields"][0]["value"] = json!("abc");
        assert!(check(invalid).is_err());
        assert_eq!(fs::read_to_string(&config)?, before);
        let approve = || check(complete.clone());
        assert!(
            approve()?
                .step("User request".into())
                .arguments
                .contains(&("issue.severity".into(), "3".into()))
        );
        assert!(approve()?.execute(&project, &observed, &|| false).is_err());
        fs::write(&source, "fn changed_during_planning() {}\n")?;
        let stale_input = approve()?;
        let error = stale_input
            .execute(&project, &observed, &|| true)
            .expect_err("the agent read the previous source");
        assert!(error.to_string().contains("a.rs"), "{error}");
        assert_eq!(fs::read_to_string(&config)?, before);
        fs::write(&source, "fn demo() {}\n")?;
        let replay = approve()?;
        let stale = check(json!({"name":"unrelated"}))?;
        assert_eq!(approve()?.execute(&project, &observed, &|| true)?, "bug");
        let saved = fs::read_to_string(&config)?;
        let catalog = Document::tag_catalog(
            project.catalog(&|| true)?,
            Default::default(),
            Default::default(),
        );
        assert!(
            catalog
                .outline
                .nodes
                .iter()
                .any(|row| row.path == "Tags#project/bug" && row.label == "#bug")
        );
        assert!(!metadata.join("views/a.rs/@tags.yaml").exists());
        assert_eq!(fs::read_to_string(source)?, "fn demo() {}\n");
        assert!(replay.execute(&project, &observed, &|| true).is_err());
        assert!(stale.execute(&project, &observed, &|| true).is_err());
        assert_eq!(fs::read_to_string(&config)?, saved);
        assert_eq!(
            check(default)?.execute(&project, &observed, &|| true)?,
            "later"
        );
        Ok(())
    }
}
