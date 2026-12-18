//! A project tag proposal becomes writable only through the reader's approved plan.
use std::io;

use ardent_core::actions::DraftProperty;
use ardent_core::project_tags::{TagDraft, TagHost};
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

    pub(super) fn check(self, project: &Project, active: &dyn Fn() -> bool) -> io::Result<Preview> {
        let draft = self.into_draft()?;
        let (revision, outstanding) = project.preview_tag(&draft, active)?;
        Ok(Preview {
            draft,
            revision,
            outstanding,
        })
    }
}

pub(super) struct Preview {
    draft: TagDraft,
    pub(super) revision: String,
    outstanding: Vec<DraftProperty>,
}

impl Preview {
    pub(super) fn response(&self) -> io::Result<Value> {
        if self.outstanding.is_empty() {
            Ok(json!({"complete": self.draft}))
        } else {
            Ok(json!({"outstanding": serde_json::to_value(&self.outstanding)?}))
        }
    }

    pub(super) fn review(self) -> io::Result<Reviewed> {
        if let Some(field) = self.outstanding.first() {
            return Err(io::Error::other(format!(
                "{} is required",
                field.declaration
            )));
        }
        Ok(Reviewed {
            draft: self.draft,
            revision: self.revision,
        })
    }
}

pub(super) struct Reviewed {
    draft: TagDraft,
    revision: String,
}

impl Reviewed {
    pub(super) fn step(&self, reason: String) -> PlanStep {
        PlanStep {
            summary: format!("Create project tag #{}", self.draft.name),
            reason,
            details: vec![
                format!("target: #{}", self.draft.name),
                "action: @create-tag".into(),
                format!("base: #{}", self.draft.type_tag),
            ],
            initialized_type: None,
            moves: Vec::new(),
            replacements: Vec::new(),
            replaces_contents: false,
            arguments: self.draft.fields.clone().into_iter().collect(),
        }
    }

    pub(super) fn execute(
        self,
        host: &dyn TagHost,
        active: &dyn Fn() -> bool,
    ) -> io::Result<String> {
        if !active() {
            return Err(io::Error::other("Plan execution cancelled"));
        }
        host.create_tag(&self.draft, &self.revision, None, active)?;
        Ok(self.draft.name)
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
        let check = |input| proposal(input)?.check(&project, &|| true);
        let property = check(json!({"name":"flag","base":"system.property"}))?.response()?;
        let fields = property["outstanding"]
            .as_array()
            .expect("required property fields");
        assert!(
            fields
                .iter()
                .any(|field| field["declaration"] == "system.property.type"
                    && field["value_type"] == "TypeReference")
        );
        let default = json!({"name":"later","base":null,"fields":[]});
        let cancelled = check(default.clone())?.review()?;
        let step = cancelled.step("User request".into());
        assert_eq!(
            step.details,
            ["target: #later", "action: @create-tag", "base: #system.tag"]
        );
        assert_eq!(step.reason, "User request");
        drop(cancelled);
        let missing = json!({"name":"bug","base":"issue","fields":[]});
        let preview = check(missing.clone())?.response()?;
        assert_eq!(preview["outstanding"][0]["declaration"], "issue.severity");
        assert!(check(missing)?.review().is_err());
        let complete = json!({"name":"bug","base":"issue","fields":[{"declaration":"issue.severity","value":"3"}]});
        let mut invalid = complete.clone();
        invalid["fields"][0]["value"] = json!("0");
        let failure = check(invalid).err().expect("invalid completed tag");
        assert!(
            failure.to_string().contains("Positive severity required"),
            "{failure}"
        );
        assert_eq!(fs::read_to_string(&config)?, before);
        let approve = || check(complete.clone())?.review();
        assert!(
            approve()?
                .step("User request".into())
                .arguments
                .contains(&("issue.severity".into(), "3".into()))
        );
        assert!(approve()?.execute(&project, &|| false).is_err());
        assert_eq!(fs::read_to_string(&config)?, before);
        let replay = approve()?;
        let stale = check(json!({"name":"unrelated"}))?.review()?;
        assert_eq!(approve()?.execute(&project, &|| true)?, "bug");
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
        assert!(replay.execute(&project, &|| true).is_err());
        assert!(stale.execute(&project, &|| true).is_err());
        assert_eq!(fs::read_to_string(&config)?, saved);
        assert_eq!(
            check(default)?.review()?.execute(&project, &|| true)?,
            "later"
        );
        Ok(())
    }
}
