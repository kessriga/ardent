mod contract;
mod transport;

use serde_json::{Value, json};
use std::io;
use std::path::Path;
use std::process::Stdio;
use tokio::process::{Child, Command};
use tokio::sync::oneshot::{self, Receiver};
use transport::Server;

pub(super) trait Tools {
    fn call(&mut self, name: &str, args: Value) -> io::Result<Value>;
    fn status(&mut self, message: &str);
    fn cancelled(&self) -> bool;
}

pub(super) fn plan(project: &Path, prompt: &str, tools: &mut impl Tools) -> io::Result<String> {
    let mut server = Server::start(project, tools)?;
    server.request(
        "initialize",
        json!({
            "clientInfo":{"name":"ardent","version":env!("CARGO_PKG_VERSION")},
            "capabilities":{"experimentalApi":true}
        }),
        tools,
    )?;
    server.send(json!({"method":"initialized"}), tools)?;
    check_layers(&mut server, tools)?;
    sign_in(&mut server, tools, project)?;
    check_layers(&mut server, tools)?;
    let options = json!({
        "ephemeral": true,
        "approvalPolicy": "never",
        "sandbox": "read-only",
        "modelProvider": "openai",
        "environments": [],
        "selectedCapabilityRoots": [],
        "runtimeWorkspaceRoots": [],
        "cwd": server.cwd(),
        "dynamicTools": contract::dynamic_tools(),
        "developerInstructions": contract::INSTRUCTIONS
    });
    let thread = server.request("thread/start", options, tools)?;
    check_thread(&thread)?;
    let id = string(&thread, "/thread/id")?;
    let mcp = server.request(
        "mcpServerStatus/list",
        json!({"limit":1,"threadId":id}),
        tools,
    )?;
    if !mcp["data"].as_array().is_some_and(Vec::is_empty) || !mcp["nextCursor"].is_null() {
        return Err(io::Error::other(
            "Independent MCP tools are active in the Codex session",
        ));
    }
    tools.status("Planning with Codex…");
    let turn = server.request(
        "turn/start",
        json!({
            "threadId": id,
            "environments": [],
            "input": [{"type":"text","text":prompt}],
            "outputSchema": contract::output_schema()
        }),
        tools,
    )?;
    read_turn(&mut server, tools, id, string(&turn, "/turn/id")?)
}

fn check_layers(server: &mut Server, tools: &impl Tools) -> io::Result<()> {
    let config = server.request(
        "config/read",
        json!({"cwd":server.cwd(),"includeLayers":true}),
        tools,
    )?;
    check_tool_settings(&config["config"])?;
    let layers = config["layers"]
        .as_array()
        .ok_or_else(|| io::Error::other("Codex did not report its configuration layers"))?;
    if layers.iter().any(|layer| {
        layer.pointer("/name/type").and_then(Value::as_str) != Some("sessionFlags")
            && !layer["config"]
                .as_object()
                .is_some_and(serde_json::Map::is_empty)
    }) {
        return Err(io::Error::other(
            "Codex loaded additional settings into Ardent's isolated session",
        ));
    }
    let managed = server.request("configRequirements/read", json!({}), tools)?;
    let requirements = managed
        .get("requirements")
        .ok_or_else(|| io::Error::other("Codex did not report its managed requirements"))?;
    check_managed_requirements(requirements)
}

fn check_tool_settings(config: &Value) -> io::Result<()> {
    for (name, enabled) in transport::DISABLED
        .iter()
        .map(|name| (*name, false))
        .chain([("skip_host_skill_discovery", true)])
    {
        if config["features"][name].as_bool() != Some(enabled) {
            return Err(io::Error::other(format!(
                "Codex app-server did not confirm features.{name}={enabled}"
            )));
        }
    }
    if config["web_search"] != "disabled" {
        return Err(io::Error::other(
            "Codex app-server did not confirm that web search is disabled",
        ));
    }
    Ok(())
}

fn check_managed_requirements(requirements: &Value) -> io::Result<()> {
    if requirements.is_null() {
        return Ok(());
    }
    let settings = requirements
        .as_object()
        .ok_or_else(|| io::Error::other("Codex returned invalid managed requirements"))?;
    for (key, value) in settings {
        let conflicts = match key.as_str() {
            "allowLocal" => value != true,
            _ if value.is_null() => false,
            "allowedLoginMethods"
            | "allowedApprovalPolicies"
            | "allowedApprovalsReviewers"
            | "allowedSandboxModes"
            | "allowedPermissionProfiles"
            | "allowedWebSearchModes"
            | "allowedWindowsSandboxImplementations"
            | "enforceResidency" => false,
            "modelProvider" => value != "openai",
            "cliAuthCredentialsStore" => value != "file",
            "allowRemoteControl"
            | "allowAppshots"
            | "allowLoginShell"
            | "allowBrowserAndComputerUse" => value != false,
            "featureRequirements" => !value.as_object().is_some_and(|features| {
                features.iter().all(|(feature, enabled)| {
                    (feature == "skip_host_skill_discovery" && enabled == true)
                        || (transport::DISABLED.contains(&feature.as_str()) && enabled == false)
                })
            }),
            _ => true,
        };
        if conflicts {
            return Err(io::Error::other(format!(
                "Managed Codex setting {key} conflicts with project-tool isolation"
            )));
        }
    }
    Ok(())
}

fn check_thread(thread: &Value) -> io::Result<()> {
    if thread["approvalPolicy"] != "never"
        || thread["sandbox"] != json!({"type":"readOnly","networkAccess":false})
        || thread["modelProvider"] != "openai"
        || !thread["instructionSources"]
            .as_array()
            .is_some_and(Vec::is_empty)
    {
        return Err(io::Error::other(
            "Codex did not confirm the requested project-tool restrictions",
        ));
    }
    Ok(())
}

fn sign_in(server: &mut Server, tools: &mut impl Tools, project: &Path) -> io::Result<()> {
    let account = server.request("account/read", json!({"refreshToken":false}), tools)?;
    if account.pointer("/account/type").and_then(Value::as_str) == Some("chatgpt") {
        return Ok(());
    }
    let login = server.request("account/login/start", json!({"type":"chatgpt"}), tools)?;
    let url = string(&login, "/authUrl")?;
    if !["https://auth.openai.com/", "https://chatgpt.com/"]
        .iter()
        .any(|prefix| url.starts_with(prefix))
        || url.chars().any(char::is_control)
    {
        return Err(io::Error::other(
            "Codex returned an invalid sign-in address",
        ));
    }
    let login_id = string(&login, "/loginId")?;
    let fallback = || format!("Open this address to sign in with ChatGPT: {url}");
    let mut browser_failure = open_browser(url, project, server.cwd());
    match &browser_failure {
        Ok(_) => tools.status("Complete Sign in with ChatGPT in your browser. Press q to cancel."),
        Err(_) => tools.status(&fallback()),
    }
    loop {
        if browser_failure
            .as_mut()
            .is_ok_and(|failure| failure.try_recv().is_ok())
        {
            tools.status(&fallback());
        }
        let Some(msg) = server.poll(tools)? else {
            continue;
        };
        if msg["method"] == "account/login/completed"
            && msg.pointer("/params/loginId").and_then(Value::as_str) == Some(login_id)
        {
            if msg.pointer("/params/success").and_then(Value::as_bool) != Some(true) {
                return Err(io::Error::other("ChatGPT sign-in was cancelled or failed"));
            }
            break;
        }
    }
    let account = server.request("account/read", json!({"refreshToken":false}), tools)?;
    if account.pointer("/account/type").and_then(Value::as_str) != Some("chatgpt") {
        return Err(io::Error::other("Codex could not confirm ChatGPT sign-in"));
    }
    Ok(())
}

fn open_browser(url: &str, project: &Path, scratch: &Path) -> io::Result<Receiver<()>> {
    let search = transport::external_path(project)?;
    #[cfg(target_os = "macos")]
    let mut command = Command::new("/usr/bin/open");
    #[cfg(windows)]
    let mut command = {
        let system =
            std::env::var_os("SystemRoot").ok_or_else(|| io::Error::other("Missing SystemRoot"))?;
        let system = Path::new(&system).join("System32");
        let mut command = Command::new(system.join("rundll32.exe"));
        let mut handler = system.join("url.dll").into_os_string();
        handler.push(",FileProtocolHandler");
        command.arg(handler);
        command
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let mut command = Command::new(transport::external_program("xdg-open", &search, project)?);
    let child = ardent_execution::wait(async {
        command
            .kill_on_drop(true)
            .arg(url)
            .current_dir(scratch)
            .env("PATH", search)
            .env_remove("BROWSER")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    })??;
    report_launch_failure(child)
}

fn report_launch_failure(mut child: Child) -> io::Result<Receiver<()>> {
    let (mut failed, result) = oneshot::channel();
    ardent_execution::background(async move {
        tokio::select! {
            status=child.wait()=> {
                if !status.is_ok_and(|status|status.success()){let _=failed.send(());}
            }
            _=failed.closed()=>{let _=child.kill().await;}
        }
    })?;
    Ok(result)
}

fn read_turn(
    server: &mut Server,
    tools: &mut impl Tools,
    thread_id: &str,
    turn_id: &str,
) -> io::Result<String> {
    let mut output = None;
    let read_tools = contract::dynamic_tools();
    loop {
        let msg = server.receive(tools)?;
        let params = &msg["params"];
        if let Some(id) = msg.get("id") {
            if msg["method"] == "item/tool/requestUserInput"
                && params["threadId"] == thread_id
                && params["turnId"] == turn_id
            {
                let question = params
                    .pointer("/questions/0/question")
                    .and_then(Value::as_str)
                    .unwrap_or("Clarify the intended edit.");
                return Ok(json!({"reply":{"question":question}}).to_string());
            }
            if msg["method"] != "item/tool/call"
                || params["threadId"] != thread_id
                || params["turnId"] != turn_id
                || !params["namespace"].is_null()
            {
                return Err(io::Error::other("Codex requested an unexpected capability"));
            }
            let name = string(params, "/tool")?;
            if !read_tools
                .as_array()
                .is_some_and(|tools| tools.iter().any(|tool| tool["name"] == name))
            {
                return Err(io::Error::other(
                    "Codex requested a tool outside the project read tools",
                ));
            }
            let result = tools.call(name, params["arguments"].clone());
            let success = result.is_ok();
            let text = result
                .map(|value| value.to_string())
                .unwrap_or_else(|error| error.to_string());
            server.send(json!({
                "id": id,
                "result": {"success": success, "contentItems": [{"type":"inputText","text":text}]}
            }), tools)?;
        } else if params["threadId"] == thread_id {
            match msg["method"].as_str() {
                Some("item/completed")
                    if params["turnId"] == turn_id && params["item"]["type"] == "agentMessage" =>
                {
                    output = Some(string(params, "/item/text")?.to_owned());
                }
                Some("turn/completed") if params["turn"]["id"] == turn_id => {
                    if params["turn"]["status"] != "completed" {
                        let error = params
                            .pointer("/turn/error/message")
                            .and_then(Value::as_str)
                            .unwrap_or("Codex turn interrupted");
                        return Err(io::Error::other(error.to_owned()));
                    }
                    return output.ok_or_else(|| io::Error::other("Codex returned no reply"));
                }
                _ => {}
            }
        }
    }
}

fn string<'a>(value: &'a Value, path: &str) -> io::Result<&'a str> {
    value
        .pointer(path)
        .and_then(Value::as_str)
        .ok_or_else(|| io::Error::other(format!("Incomplete Codex response: {path}")))
}

#[cfg(test)]
mod tests {
    use super::{
        check_managed_requirements, check_thread, check_tool_settings, contract, transport,
    };
    use serde_json::json;

    #[test]
    fn move_guidance_distinguishes_the_advertised_argument_lists() {
        for term in [
            "before or after",
            "into",
            "allowed-values",
            "rust.move",
            "notes",
        ] {
            assert!(contract::INSTRUCTIONS.contains(term), "{term}");
        }
    }

    #[test]
    fn checks_effective_tool_settings_before_planning() {
        let mut config =
            json!({"features": {"skip_host_skill_discovery": true}, "web_search": "disabled"});
        for &name in transport::DISABLED {
            config["features"][name] = false.into();
        }
        assert!(check_tool_settings(&config).is_ok());
        for reported in [json!(true), json!(null)] {
            config["features"]["shell_tool"] = reported;
            let error = check_tool_settings(&config).expect_err("shell must be disabled");
            assert!(error.to_string().contains("shell_tool"));
        }
    }

    #[test]
    fn only_a_confirmed_read_only_thread_can_plan() {
        let mut thread = json!({"approvalPolicy":"never","sandbox":{"type":"readOnly","networkAccess":false},
            "modelProvider":"openai","instructionSources":[]});
        assert!(check_thread(&thread).is_ok());
        thread["sandbox"]["networkAccess"] = true.into();
        assert!(check_thread(&thread).is_err());
        assert!(check_thread(&json!({})).is_err());
        let tools = contract::dynamic_tools();
        let names = tools
            .as_array()
            .into_iter()
            .flatten()
            .map(|t| t["name"].as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            [
                Some("list_files"),
                Some("read_file"),
                Some("outline"),
                Some("actions"),
                Some("preview"),
                Some("list_tags"),
                Some("preview_tag")
            ]
        );
    }

    #[test]
    fn managed_requirements_cannot_restore_independent_tools() {
        for supported in [
            json!(null),
            json!({"allowedSandboxModes":["read-only"]}),
            json!({"allowedLoginMethods":["chatgpt"]}),
            json!({"allowedLoginMethods":["chatgpt"], "allowLocal":true}),
        ] {
            assert!(check_managed_requirements(&supported).is_ok());
        }
        for (key, value) in [
            ("featureRequirements", json!({"shell_tool":true})),
            ("hooks", json!({"managed":true})),
            ("modelProviders", json!({"openai":{}})),
            ("futureCapability", json!("on")),
            ("sqliteHome", json!("/unexpected")),
            ("allowLocal", json!(false)),
            ("allowLocal", json!("true")),
            ("allowLocal", json!(null)),
        ] {
            let settings = json!({"allowLocal":true, (key):value});
            let error = check_managed_requirements(&settings).expect_err("conflicting policy");
            assert!(error.to_string().contains(key));
        }
    }

    #[cfg(unix)]
    #[test]
    fn browser_launch_failure_reaches_the_sign_in_loop() -> std::io::Result<()> {
        let child = ardent_execution::wait(async {
            tokio::process::Command::new("/usr/bin/false").spawn()
        })??;
        let result = super::report_launch_failure(child)?;
        ardent_execution::wait(async {
            tokio::time::timeout(std::time::Duration::from_secs(5), result).await
        })?
        .map_err(std::io::Error::other)?
        .map_err(std::io::Error::other)
    }
}
