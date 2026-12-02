//! The model can inspect the project and propose actions. Only a reader-approved plan holds an executor.
mod codex;
mod plan;

use std::collections::BTreeMap;
use std::io;

use ardent_core::structure;
use ardent_tui::{AgentFeedback, AgentPlan, AgentReply, AgentRequest, HostedAgent};
use serde_json::{Value, json};

use crate::sync::{Project, SourceSnapshots, actions};
use plan::Plan;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Response {
    reply: Proposal,
}

#[derive(serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Proposal {
    Plan(Plan),
    Clarify { question: String },
}

impl HostedAgent for Project {
    fn plan(&self, request: AgentRequest, feedback: &AgentFeedback) -> io::Result<AgentReply> {
        let root = self.root.canonicalize()?;
        let state = crate::xdg::home("XDG_DATA_HOME", ".local/share")
            .ok_or_else(|| io::Error::other("Cannot locate Codex user data"))?
            .join("ardent/codex");
        // Never start a credential store in a directory offered by the project read tools.
        if state
            .ancestors()
            .find_map(|p| p.canonicalize().ok())
            .is_some_and(|p| p.starts_with(&root))
        {
            return Err(io::Error::other(
                "Codex credentials must be stored outside the open project",
            ));
        }
        let bytes = self.outline_source(&request.file)?;
        if structure::content_hash(&bytes) != request.revision {
            return Err(io::Error::other(
                "Source changed before planning. Refresh the selection and submit a new request.",
            ));
        }
        let outline = self.agent_outline(&request.file, &bytes)?;
        if !outline
            .nodes
            .iter()
            .any(|node| node.path == request.node_path)
        {
            return Err(io::Error::other(
                "The selected node is no longer in the outline.",
            ));
        }
        let prompt = json!({
            "request": request.prompt,
            "clarifications": request.clarifications,
            "selected_file": request.file,
            "selected_node": request.node_path,
            "source_revision": request.revision,
            "outline": outline.nodes
        });
        let mut tools = ProjectTools {
            project: self,
            snapshots: SourceSnapshots::new()?,
            feedback,
            revisions: request.observed_revisions,
        };
        tools.observe(&request.file, request.revision)?;
        let response = codex::plan(&root, &prompt.to_string(), &mut tools)?;
        let response: Response = serde_json::from_str(&response).map_err(io::Error::other)?;
        let plan = match response.reply {
            Proposal::Plan(plan) => plan,
            Proposal::Clarify { question } if !question.trim().is_empty() => {
                return Ok(AgentReply::Clarify {
                    question,
                    observed_revisions: tools.revisions,
                });
            }
            Proposal::Clarify { .. } => {
                return Err(io::Error::other("Codex returned an empty question"));
            }
        };
        let descriptions = plan.review(self, &tools.revisions)?;
        let revisions = tools.revisions;
        let project = self.clone();
        AgentPlan::new(descriptions, move |feedback| {
            plan.execute(&project, revisions, feedback)
        })
        .map(AgentReply::Plan)
    }
}

struct ProjectTools<'a> {
    project: &'a Project,
    snapshots: SourceSnapshots,
    feedback: &'a AgentFeedback,
    revisions: BTreeMap<String, String>,
}

impl ProjectTools<'_> {
    fn observe(&mut self, file: &str, revision: String) -> io::Result<String> {
        let seen = self
            .revisions
            .entry(file.to_owned())
            .or_insert_with(|| revision.clone());
        if *seen != revision {
            return Err(io::Error::other(
                "Source changed during planning. Submit a new request.",
            ));
        }
        Ok(revision)
    }
}

impl Project {
    fn action_signatures(&self, node: &str, revision: &str) -> io::Result<Vec<Value>> {
        let mut actions = Vec::new();
        for signature in self.discover(node, Some(revision))? {
            let mut parameters = vec![
                json!({"name":"child_type","type":"string","required":true,"allowed":[signature.child_type]}),
            ];
            parameters.extend(signature.arguments.iter().map(|arg|
                json!({"name":arg.name,"type":"string","required":arg.required,"constraint":arg.constraint})));
            actions.push(json!({"verb":"create","node_path":node,"parameters":parameters}));
        }
        for action in self.discover_properties(node, Some(revision))? {
            actions.push(
                json!({"verb":"set","node_path":action.node_path,"parameters":[
                    {"name":"property","type":"string","required":true,"allowed":[action.property]},
                    {"name":"value","type":"string","required":true,"constraint":action.constraint}
                ]}),
            );
        }
        Ok(actions)
    }
}

impl codex::Tools for ProjectTools<'_> {
    fn call(&mut self, name: &str, args: Value) -> io::Result<Value> {
        let argument = |key: &str| {
            args.get(key)
                .and_then(Value::as_str)
                .ok_or_else(|| io::Error::other(format!("missing {key}")))
        };
        match name {
            "list_files" => Ok(json!(self.project.readable_files()?)),
            "read_file" => {
                let file = argument("path")?;
                let offset = args
                    .get("offset")
                    .map(|v| {
                        v.as_u64()
                            .ok_or_else(|| io::Error::other("expected a byte offset"))
                    })
                    .transpose()?
                    .unwrap_or(0);
                let page = self
                    .snapshots
                    .page(self.project, file, offset, || self.feedback.active())?;
                self.observe(file, page.revision.clone())?;
                let mut reply = json!(page);
                reply["path"] = json!(file);
                Ok(reply)
            }
            "outline" => {
                let file = argument("path")?;
                let bytes = self.project.outline_source(file)?;
                let revision = self.observe(file, structure::content_hash(&bytes))?;
                let outline = self.project.agent_outline(file, &bytes)?;
                Ok(json!({"path":file,"revision":revision,"nodes":outline.nodes}))
            }
            "actions" => {
                let node = argument("node_path")?;
                let file = actions::source_file(node);
                let bytes = self.project.outline_source(&file)?;
                let revision = self.observe(&file, structure::content_hash(&bytes))?;
                let signatures = self.project.action_signatures(node, &revision)?;
                Ok(json!({"revision":revision,"actions":signatures}))
            }
            _ => Err(io::Error::other("unknown project read tool")),
        }
    }

    fn status(&mut self, message: &str) {
        self.feedback.status(message);
    }
    fn cancelled(&self) -> bool {
        !self.feedback.active()
    }
}
