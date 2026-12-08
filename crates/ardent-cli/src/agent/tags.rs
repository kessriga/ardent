//! A project tag proposal becomes writable only through the reader's approved plan.
use std::io;

use ardent_core::project_tags::{TagCatalog, TagDraft, TagHost};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Creation {
    name: String,
    #[serde(rename = "type")]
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

    pub(super) fn preview(self, catalog: &TagCatalog) -> io::Result<Value> {
        let draft = self.into_draft()?;
        let required = draft.required_fields(&catalog.definitions)?;
        let missing: Vec<_> = required
            .iter()
            .filter(|field| !draft.fields.contains_key(&field.declaration))
            .collect();
        if !missing.is_empty() {
            return Ok(json!({"outstanding": missing}));
        }
        draft.values(&catalog.definitions)?;
        Ok(json!({"complete": draft}))
    }

    pub(super) fn review(self, catalog: &TagCatalog) -> io::Result<Reviewed> {
        let draft = self.into_draft()?;
        draft.values(&catalog.definitions)?;
        Ok(Reviewed {
            draft,
            revision: catalog.revision.clone(),
        })
    }
}

pub(super) struct Reviewed {
    draft: TagDraft,
    revision: String,
}

impl Reviewed {
    pub(super) fn description(&self) -> String {
        let draft = &self.draft;
        let mut description = format!(
            "Create project tag #{} with type #{}",
            draft.name, draft.type_tag
        );
        for (field, value) in &draft.fields {
            description.push_str(&format!(" {field} = {value:?}"));
        }
        description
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
    use crate::sync::Project;
    use std::fs;

    fn proposal(input: Value) -> io::Result<Creation> {
        let response: Response = serde_json::from_value(json!({"reply":{"create_tag":input}}))?;
        let Proposal::CreateTag { create_tag } = response.reply else {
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
        let before = "schema: 1\ntag-definitions: {issue: {properties: {severity: {value-type: integer, required: true}}}}\n";
        fs::write(&config, before)?;
        let source = dir.path().join("a.rs");
        fs::write(&source, "fn demo() {}\n")?;
        let project = Project::new(dir.path());
        let catalog = project.catalog(&|| true)?;
        let default = json!({"name":"later","type":null,"fields":[]});
        let cancelled = proposal(default.clone())?.review(&catalog)?;
        assert!(cancelled.description().contains("type #tag"));
        drop(cancelled);
        let missing = json!({"name":"bug","type":"issue","fields":[]});
        let preview = proposal(missing.clone())?.preview(&catalog)?;
        assert_eq!(preview["outstanding"][0]["declaration"], "issue.severity");
        assert!(proposal(missing)?.review(&catalog).is_err());
        let complete = json!({"name":"bug","type":"issue","fields":[{"declaration":"issue.severity","value":"3"}]});
        let approve = || proposal(complete.clone())?.review(&catalog);
        assert!(approve()?.description().contains(r#"issue.severity = "3""#));
        assert!(approve()?.execute(&project, &|| false).is_err());
        assert_eq!(fs::read_to_string(&config)?, before);
        let replay = approve()?;
        let stale = proposal(json!({"name":"unrelated"}))?.review(&catalog)?;
        assert_eq!(approve()?.execute(&project, &|| true)?, "bug");
        let saved = fs::read_to_string(&config)?;
        assert!(project.catalog(&|| true)?.definitions.contains_tag("bug"));
        assert!(!metadata.join("views/a.rs/@tags.yaml").exists());
        assert_eq!(fs::read_to_string(source)?, "fn demo() {}\n");
        assert!(replay.execute(&project, &|| true).is_err());
        assert!(stale.execute(&project, &|| true).is_err());
        assert_eq!(fs::read_to_string(&config)?, saved);
        let fresh = project.catalog(&|| true)?;
        assert_eq!(
            proposal(default)?
                .review(&fresh)?
                .execute(&project, &|| true)?,
            "later"
        );
        Ok(())
    }
}
