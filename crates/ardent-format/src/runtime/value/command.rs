//! Only command instances can suspend for terminal interaction.
use std::collections::{BTreeMap, BTreeSet};

use ardent_core::commands::{CommandError, Interaction, Question, Response};
use ardent_core::config;
use ardent_core::tags::{MemberDefinition, Members, ValueType};
use ardent_core::view::FieldValue;
use wasmtime::component::{InstancePre, Linker};

use super::{FUEL, HostState, Metadata, RuntimeError, ValuePlugins, limited_store};
use crate::runtime::{exports_interface, wasi};

mod bindings {
    wasmtime::component::bindgen!({
        path: "../../wit/value",
        world: "command-plugin",
        exports: { "ardent:value/commands.run-command": async },
    });
}

use bindings::exports::ardent::value::commands::{ArgumentType, ArgumentValue};

pub struct ValueCommand {
    pub name: String,
    pub title: String,
    pub arguments: Members,
}

pub(super) fn describe(
    compiled: &InstancePre<HostState>,
    metadata: &Metadata,
) -> Result<BTreeMap<String, Vec<ValueCommand>>, RuntimeError> {
    let mut commands = BTreeMap::<String, Vec<ValueCommand>>::new();
    if !exports_interface(compiled, "ardent:value/commands@0.1.0") {
        return Ok(commands);
    }
    let mut store = limited_store(compiled.engine())?;
    store.set_fuel(FUEL)?;
    let instance = compiled.instantiate(&mut store)?;
    let bindings = bindings::CommandPlugin::new(&mut store, &instance)?;
    let mut names = BTreeSet::new();
    for cmd in bindings
        .ardent_value_commands()
        .call_describe_commands(&mut store)?
    {
        if !metadata
            .types
            .iter()
            .any(|ty| ty.name == cmd.kind && ty.property_base.is_some())
            || !config::valid_property_name(&cmd.name)
            || cmd.title.trim().is_empty()
            || cmd.title.chars().any(char::is_control)
            || !names.insert(cmd.name.clone())
        {
            return Err(RuntimeError::Invalid("invalid or duplicate value command"));
        }
        let mut arguments = Members::default();
        for arg in cmd.arguments {
            let kind = match arg.kind {
                ArgumentType::Text => ValueType::String,
                ArgumentType::Integer => ValueType::Integer,
                ArgumentType::Boolean => ValueType::Boolean,
            };
            if !config::valid_property_name(&arg.name)
                || arguments
                    .insert(arg.name, MemberDefinition::required_argument(kind))
                    .is_some()
            {
                return Err(RuntimeError::Invalid(
                    "invalid or duplicate command argument",
                ));
            }
        }
        commands.entry(cmd.kind).or_default().push(ValueCommand {
            name: cmd.name,
            title: cmd.title,
            arguments,
        });
    }
    Ok(commands)
}

impl ValueCommand {
    fn bind(&self, values: &[String]) -> Result<Vec<ArgumentValue>, CommandError> {
        let parameters = self.arguments.action_parameters();
        if values.len() != parameters.len() {
            return Err(CommandError::Arguments(format!(
                "Expected {} arguments",
                parameters.len()
            )));
        }
        parameters
            .iter()
            .zip(values)
            .map(|(arg, text)| match arg.value_type.parse(text) {
                Some(FieldValue::Text(value)) => Ok(ArgumentValue::Text(value)),
                Some(FieldValue::Flag(value)) => Ok(ArgumentValue::Boolean(value)),
                Some(FieldValue::Integer(value)) => Ok(ArgumentValue::Integer(value)),
                Some(FieldValue::Unsigned(value)) => Ok(ArgumentValue::Unsigned(value)),
                _ => Err(CommandError::Arguments(format!(
                    "Expected {} for {}",
                    arg.value_type.type_name(),
                    arg.name
                ))),
            })
            .collect()
    }
}

fn link(linker: &mut Linker<HostState>, ui: Interaction) -> wasmtime::Result<()> {
    let prompt = ui.clone();
    linker
        .root()
        .func_wrap_async("prompt", move |_, (label,): (String,)| {
            let ui = prompt.clone();
            Box::new(async move { Ok((ui.prompt(label).await?,)) })
        })?;
    let result = ui.clone();
    linker
        .root()
        .func_wrap_async("show-result", move |_, (message,): (String,)| {
            let ui = result.clone();
            Box::new(async move {
                ui.ask(Question::Result(message)).await?;
                Ok(())
            })
        })?;
    let confirm = ui.clone();
    linker
        .root()
        .func_wrap_async("confirm", move |_, (message,): (String,)| {
            let ui = confirm.clone();
            Box::new(async move {
                Ok((ui.ask(Question::Confirm(message)).await? == Response::Confirmed(true),))
            })
        })?;
    linker
        .root()
        .func_wrap_async("review-edit", move |mut store, (candidate,): (String,)| {
            let ui = ui.clone();
            Box::new(async move {
                ui.ask(Question::Review(candidate.clone())).await?;
                store.data_mut().reviewed = Some(candidate);
                Ok((true,))
            })
        })
}

impl ValuePlugins {
    /// Return only a validated candidate. The caller owns the target, permissions and write.
    pub async fn run_command(
        &self,
        kind: &str,
        id: &str,
        text: &str,
        arguments: &[String],
        ui: Interaction,
    ) -> Result<String, RuntimeError> {
        let (plugin, ty) = self.resolve(kind)?;
        let local = id
            .strip_prefix(&format!("{}.", plugin.metadata.name))
            .and_then(|name| {
                self.commands(kind)
                    .iter()
                    .find(|command| command.name == name)
            })
            .ok_or(CommandError::Unavailable(
                "Command unavailable for this type",
            ))?;
        let arguments = local.bind(arguments)?;
        self.parse(kind, text)?;
        let component = plugin.compiled.component();
        let mut linker = Linker::new(component.engine());
        link(&mut linker, ui.clone())?;
        wasi::link(&mut linker, component)?;
        let mut store = limited_store(component.engine())?;
        store.set_fuel(FUEL)?;
        store.fuel_async_yield_interval(Some(100_000))?;
        let instance = linker.instantiate_async(&mut store, component).await?;
        let bindings = bindings::CommandPlugin::new(&mut store, &instance)?;
        let candidate = bindings
            .ardent_value_commands()
            .call_run_command(&mut store, &local.name, &ty.name, text, &arguments)
            .await
            .map_err(|err| {
                if ui.cancelled() {
                    RuntimeError::Command(CommandError::Cancelled)
                } else {
                    err.into()
                }
            })?
            .map_err(RuntimeError::Value)?;
        self.parse(kind, &candidate)?;
        if let Some(reviewed) = &store.data().reviewed {
            if reviewed != &candidate {
                return Err(RuntimeError::Invalid("command changed the reviewed edit"));
            }
        } else if component
            .component_type()
            .imports(component.engine())
            .any(|(name, _)| matches!(name, "prompt" | "show-result" | "confirm" | "review-edit"))
        {
            ui.ask(Question::Review(candidate.clone())).await?;
        }
        Ok(candidate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::value::ValuePlugin;
    use std::task::{Context, Poll, Waker};

    fn interactive() -> Result<ValuePlugins, RuntimeError> {
        let mut providers = ValuePlugins::default();
        providers.insert(ValuePlugin::compile(
            include_bytes!("../../../tests/components/test-command.wasm"),
            None,
            "datetime",
            "0.1.0",
        )?);
        Ok(providers)
    }

    #[test]
    fn direct_invocation_checks_arguments_before_the_guest_can_prompt() -> Result<(), RuntimeError>
    {
        let providers = interactive()?;
        let kind = "datetime.DateTime";
        let command = providers
            .commands(kind)
            .iter()
            .find(|command| command.name == "previousDate")
            .expect("declared command");
        let parameters = command.arguments.action_parameters();
        assert_eq!(parameters.len(), 1);
        assert_eq!(parameters[0].name, "days");
        assert_eq!(parameters[0].value_type, ValueType::Integer);
        assert!(parameters[0].required);
        for values in [vec![], vec!["today".into()], vec!["1".into(), "2".into()]] {
            let ui = Interaction::default();
            let mut run = Box::pin(providers.run_command(
                kind,
                "datetime.previousDate",
                "2028-02-28",
                &values,
                ui.clone(),
            ));
            assert!(matches!(
                run.as_mut().poll(&mut Context::from_waker(Waker::noop())),
                Poll::Ready(Err(RuntimeError::Command(CommandError::Arguments(_))))
            ));
            assert!(!ui.waiting());
        }
        Ok(())
    }

    #[test]
    fn guest_resumes_in_place_and_cannot_replace_a_reviewed_date() -> Result<(), RuntimeError> {
        let providers = interactive()?;
        for name in ["Ada", "substitute", "cancel", "decline"] {
            let ui = Interaction::default();
            let mut run = Box::pin(providers.run_command(
                "datetime.DateTime",
                "datetime.nextDate",
                "2028-02-28",
                &[],
                ui.clone(),
            ));
            let mut questions = Vec::new();
            let mut result = None;
            for _ in 0..100 {
                if let Poll::Ready(out) = run.as_mut().poll(&mut Context::from_waker(Waker::noop()))
                {
                    result = Some(out);
                    break;
                }
                if let Some(question) = ui.pending() {
                    let response = match &question {
                        Question::Prompt(_) => Response::Input(name.into()),
                        Question::Result(_) => Response::Continue,
                        Question::Confirm(_) => Response::Confirmed(true),
                        Question::Review(_) => {
                            ui.respond(Response::Confirmed(true));
                            assert!(ui.waiting());
                            if name == "decline" {
                                ui.cancel();
                            }
                            Response::Approved
                        }
                    };
                    questions.push(question);
                    if name == "cancel" {
                        ui.cancel();
                    }
                    ui.respond(response);
                }
            }
            let result = result.expect("bounded guest should finish");
            assert_eq!(questions.first(), Some(&Question::Prompt("Name".into())));
            if name == "cancel" {
                assert_eq!(questions.len(), 1);
            } else {
                assert_eq!(
                    questions[1..],
                    [
                        Question::Result(format!("{name}: 2028-02-29")),
                        Question::Confirm("Continue?".into()),
                        Question::Review("2028-02-29".into())
                    ]
                );
            }
            if matches!(name, "cancel" | "decline") {
                assert!(matches!(
                    result,
                    Err(RuntimeError::Command(CommandError::Cancelled))
                ));
            } else if name == "Ada" {
                assert_eq!(result?, "2028-02-29");
            } else {
                assert!(result.is_err());
            }
        }
        Ok(())
    }
}
