//! The model can inspect the project and propose actions. Only a reader-approved plan holds an executor.
mod codex;
mod plan;
mod tags;

use std::collections::BTreeMap;
use std::io;

use ardent_core::actions::{
    ActionChoice, ActionId, ActionParameter, ActionPreview, AvailableActions,
    DELETE_NODE_DESCRIPTION, PreviewRequest, PropertyBinding, SiblingPlacement,
};
use ardent_core::project_tags::TagHost;
use ardent_core::tags::ActionVerb;
use ardent_tui::{
    AgentFeedback, AgentPlan, AgentReply, AgentRequest, HostedAgent, Speaker, TAG_CATALOG,
};
use serde_json::{Value, json};

use crate::sync::{Project, SourceSnapshots, actions, views::identity::ReviewedReferences};
use plan::Plan;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Response {
    reply: Proposal,
}

#[derive(serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Proposal {
    Answer {
        answer: String,
    },
    Plan(Plan),
    CreateTag {
        create_tag: tags::Creation,
        #[serde(deserialize_with = "read_reason")]
        reason: String,
    },
    Clarify {
        question: String,
    },
}

fn read_reason<'de, D: serde::Deserializer<'de>>(input: D) -> Result<String, D::Error> {
    let reason = <String as serde::Deserialize>::deserialize(input)?;
    if reason.trim().is_empty() {
        return Err(serde::de::Error::custom("Plan steps require a reason"));
    }
    Ok(reason)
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
        let active = || feedback.active();
        let bytes = self.outline_source(&request.file, &active)?;
        let (outline, revision) = self.agent_outline(&request.file, &bytes, &active)?;
        if revision != request.revision {
            return Err(io::Error::other(
                "Source changed before planning. Refresh the selection and submit a new request.",
            ));
        }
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
            "history": request.history.iter().map(|turn| json!({
                "speaker": match turn.speaker { Speaker::Reader => "You", Speaker::Agent => "Agent" },
                "target": turn.target,
                "property": turn.property,
                "text": turn.text
            })).collect::<Vec<_>>(),
            "clarifications": request.clarifications,
            "selected_file": request.file,
            "selected_node": request.node_path,
            "selected_property": request.property,
            "source_revision": request.revision,
            "outline": outline.nodes
        });
        let mut tools = ProjectTools {
            project: self,
            snapshots: SourceSnapshots::new()?,
            feedback,
            revisions: request.observed_revisions,
        };
        observe(&mut tools.revisions, &request.file, &request.revision)?;
        let response = codex::plan(&root, &prompt.to_string(), &mut tools)?;
        let response: Response = serde_json::from_str(&response).map_err(io::Error::other)?;
        let plan = match response.reply {
            Proposal::Answer { answer } => {
                if answer.trim().is_empty() {
                    return Err(io::Error::other("Codex returned an empty answer"));
                }
                return Ok(AgentReply::Answer(answer));
            }
            Proposal::Plan(plan) => plan,
            Proposal::CreateTag { create_tag, reason } => {
                let reviewed = tools.check_tag(create_tag)?;
                let revisions = tools.revisions;
                let project = self.clone();
                let plan = AgentPlan::reviewed(vec![reviewed.step(reason)], move |feedback| {
                    let name = reviewed.execute(&project, &revisions, &|| feedback.active())?;
                    feedback.report(format!("Created project tag #{name}"), None);
                    Ok(())
                })?;
                return Ok(AgentReply::Plan(plan));
            }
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
        let reviewed = plan.review(self, &mut tools.revisions, &active)?;
        let revisions = tools.revisions;
        let project = self.clone();
        AgentPlan::reviewed(reviewed.review_steps(), move |feedback| {
            reviewed.execute(
                &project,
                revisions,
                &|| feedback.active(),
                &|message, parent| feedback.report(message, parent),
            )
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
    fn check_tag(&mut self, creation: tags::Creation) -> io::Result<tags::Preview> {
        let preview = creation.check(self.project, &mut self.revisions, &|| {
            self.feedback.active()
        })?;
        self.observe_tags(preview.review.catalog_revision())?;
        Ok(preview)
    }

    fn observe_tags(&mut self, revision: &str) -> io::Result<()> {
        let observed = self
            .revisions
            .entry(TAG_CATALOG.into())
            .or_insert_with(|| revision.to_owned());
        if observed != revision {
            return Err(io::Error::other(
                "Tags changed during planning. Review the current tag definitions.",
            ));
        }
        Ok(())
    }
}

fn verify_observations<'a>(
    project: &Project,
    observed: impl Iterator<Item = (&'a String, &'a String)>,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    for (file, revision) in observed {
        let current = if file == TAG_CATALOG {
            project.catalog(active)?.revision
        } else if revision.contains(':') {
            let bytes = project.outline_source(file, active)?;
            project.agent_outline(file, &bytes, active)?.1
        } else {
            project.readable_revision(file, active)?
        };
        if &current != revision {
            return Err(io::Error::other(format!(
                "An observed input changed: {file}. Review the plan again."
            )));
        }
    }
    Ok(())
}

fn observe_preview<T>(
    revisions: &mut BTreeMap<String, String>,
    (preview, references): (T, ReviewedReferences),
) -> io::Result<T> {
    for (file, revision) in references.observations() {
        observe(revisions, file, &revision)?;
    }
    Ok(preview)
}

// A raw source read can precede action discovery, which also pins the format owner.
fn observe(revisions: &mut BTreeMap<String, String>, file: &str, revision: &str) -> io::Result<()> {
    let seen = revisions
        .entry(file.to_owned())
        .or_insert_with(|| revision.to_owned());
    if seen == revision
        || seen
            .split_once(':')
            .is_some_and(|(source, _)| source == revision)
    {
        return Ok(());
    }
    if revision
        .split_once(':')
        .is_some_and(|(source, _)| source == seen)
    {
        *seen = revision.to_owned();
        return Ok(());
    }
    Err(io::Error::other(format!(
        "Source changed during planning. Review the current source and format for {file}.",
    )))
}

fn action_signatures(
    node: &str,
    available: AvailableActions,
    choices: Vec<ActionChoice>,
) -> Vec<Value> {
    let mut actions = Vec::new();
    for offer in &available.workspace {
        let parameters: Vec<_> = offer.arguments.iter().map(parameter).collect();
        let mut signature = json!({"verb":offer.id,"node_path":offer.node_path,"enabled":offer.enabled,
            "granted-by":offer.granted_by,"parameters":parameters,"result":offer.result});
        if let Some(reason) = available
            .blocked
            .get(&offer.node_path)
            .and_then(|b| b.get(offer.id.as_str()))
        {
            signature["reason"] = json!(reason);
        }
        if !offer.destination_effects.is_empty() {
            signature["destination-effects"] = json!(offer.destination_effects);
        }
        actions.push(signature);
    }
    if let Some(blocked) = available.blocked.get(node) {
        for (key, reason) in blocked {
            if let Some((direction, target)) = key
                .strip_prefix("move-node ")
                .and_then(|args| args.split_once(' '))
            {
                actions.push(
                    json!({"verb":"move-node", "node_path":node, "enabled":false,
                    "arguments":[direction, target], "reason":reason}),
                );
            }
        }
        for id in ["delete-node", "move-node"] {
            if let Some(reason) = blocked.get(id) {
                actions.push(json!({"verb":id,"node_path":node,"enabled":false,"reason":reason}));
            }
        }
    }
    if !available.moves.is_empty() {
        actions.push(json!({"verb":"move-node","node_path":node,
            "description":ActionVerb::MoveNode.description(),
            "parameters":SiblingPlacement::parameters().each_ref().map(parameter),
            "placements":available.moves}));
    }
    if let Some(target) = available.delete {
        actions.push(
            json!({"verb":"delete-node","node_path":target,"parameters":[],"description":DELETE_NODE_DESCRIPTION}),
        );
    }
    for (verb, kind) in [
        ("create-node", ActionVerb::CreateNode),
        ("set-property", ActionVerb::SetProperty),
    ] {
        let group: Vec<_> = choices
            .iter()
            .filter(|c| c.declaration.verb == kind)
            .collect();
        if group.is_empty() {
            continue;
        }
        let targets = group.iter().map(|choice| choice.declaration.target.clone());
        let Some(selector) = ActionParameter::selector(kind, targets) else {
            continue;
        };
        let mut parameters = vec![parameter(&selector)];
        if kind == ActionVerb::SetProperty {
            parameters.push(parameter(&ActionParameter::property_value(None)));
        }
        let offers: Vec<_> = group
            .into_iter()
            .map(|choice| {
                let mut offer = choice_signature(choice);
                let key = format!("{verb} {}", choice.declaration.target);
                if let Some(reason) = available
                    .blocked
                    .get(&choice.node_path)
                    .and_then(|b| b.get(&key))
                {
                    offer["reason"] = json!(reason);
                }
                if kind == ActionVerb::CreateNode
                    && let Some(reason) =
                        available.rejected_creations.get(&choice.declaration.target)
                {
                    offer["reason"] = json!(reason);
                }
                offer
            })
            .collect();
        actions.push(json!({"verb":verb,"node_path":node,"parameters":parameters,"offers":offers}));
    }
    actions
}

fn choice_signature(choice: &ActionChoice) -> Value {
    let parameters: Vec<_> = choice.arguments.iter().skip(1).map(parameter).collect();
    let mut signature = json!({
        "declaration":choice.declaration.target,"node_path":choice.node_path,"enabled":choice.enabled,
        "granted-by":choice.declaration.granted_by,"parameters":parameters
    });
    if let Some(offer) = choice.offer() {
        signature["verb"] = json!(offer.id);
        signature["result"] = json!(offer.result);
    }
    signature
}

fn parameter(argument: &ActionParameter) -> Value {
    let mut value = json!({"name":argument.name,"type":format!("{:?}",argument.value_type.unconfigured()),"required":argument.required});
    if argument.value_type != argument.value_type.unconfigured() {
        value["type"] = json!(argument.value_type);
    }
    if let Some(description) = &argument.description {
        value["description"] = json!(description);
    }
    if let Some(constraint) = &argument.constraint {
        value["constraint"] = json!(constraint);
    }
    if let Some(allowed) = &argument.allowed_values {
        value["allowed-values"] = json!(allowed);
    }
    value
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewCall {
    node_path: String,
    revision: String,
    verb: ActionId,
    arguments: Vec<String>,
    #[serde(default)]
    initialization: Vec<PropertyBinding>,
    scope: Option<String>,
}

impl PreviewCall {
    fn check(
        self,
        project: &Project,
        revisions: &mut BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<ActionPreview> {
        let request = PreviewRequest {
            verb: self.verb,
            arguments: self.arguments,
            initialization: self.initialization,
            scope: self.scope,
        };
        let preview =
            project.preview_agent_action(&self.node_path, &self.revision, request, active)?;
        observe(
            revisions,
            &actions::source_file(&self.node_path),
            &self.revision,
        )?;
        observe_preview(revisions, preview)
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
            "list_files" => Ok(json!(
                self.project.readable_files(&|| self.feedback.active())?
            )),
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
                observe(&mut self.revisions, file, &page.revision)?;
                let mut reply = json!(page);
                reply["path"] = json!(file);
                Ok(reply)
            }
            "outline" => {
                let file = argument("path")?;
                let active = || self.feedback.active();
                let bytes = self.project.outline_source(file, &active)?;
                let (outline, revision) = self.project.agent_outline(file, &bytes, &active)?;
                observe(&mut self.revisions, file, &revision)?;
                Ok(json!({"path":file,"revision":revision,"nodes":outline.nodes}))
            }
            "list_tags" => {
                let catalog = self.project.catalog(&|| self.feedback.active())?;
                self.observe_tags(&catalog.revision)?;
                Ok(json!({"types":catalog.definitions.tag_names().collect::<Vec<_>>()}))
            }
            "preview_tag" => {
                let creation: tags::Creation = serde_json::from_value(args)?;
                self.check_tag(creation)?.response()
            }
            "actions" => {
                let node = argument("node_path")?;
                let file = actions::source_file(node);
                let active = || self.feedback.active();
                let (actions, choices) = self.project.agent_action_choices(node, &active)?;
                let revision = actions.revision.clone();
                observe(&mut self.revisions, &file, &revision)?;
                let signatures = action_signatures(node, actions, choices);
                Ok(json!({"revision":revision,"actions":signatures}))
            }
            "preview" => {
                let call: PreviewCall = serde_json::from_value(args)?;
                let preview = call.check(self.project, &mut self.revisions, &|| {
                    self.feedback.active()
                })?;
                Ok(serde_json::to_value(preview)?)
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

#[cfg(test)]
mod conversation_tests {
    use super::*;

    #[test]
    fn replies_decode_as_one_kind_only() -> io::Result<()> {
        let decode = |reply| serde_json::from_value::<Response>(json!({"reply":reply}));
        assert!(matches!(
            decode(json!({"answer":"yes"}))?.reply,
            Proposal::Answer { .. }
        ));
        assert!(matches!(
            decode(json!({"question":"Which node?"}))?.reply,
            Proposal::Clarify { .. }
        ));
        assert!(matches!(
            decode(json!({"steps":[]}))?.reply,
            Proposal::Plan(_)
        ));
        assert!(matches!(
            decode(json!({"reason":"User request","create_tag":{"name":"flag","base":null,"fields":[]}}))?.reply,
            Proposal::CreateTag { .. }
        ));
        for malformed in [
            json!({"create_tag":{"name":"flag"}}),
            json!({"reason":"  ", "create_tag":{"name":"flag"}}),
            json!({"steps":[{"target":{"step":1},"verb":"delete-node","arguments":[]}]}),
            json!({"steps":[{"reason":"\n","target":{"step":1},"verb":"delete-node","arguments":[]}]}),
            json!({"answer":3}),
            json!({"answer":"yes","steps":[]}),
            json!({}),
        ] {
            assert!(decode(malformed).is_err());
        }
        Ok(())
    }
}
