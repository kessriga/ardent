//! Only command instances can suspend for terminal interaction.
use ardent_core::commands::{Interaction, Question};
use wasmtime::component::Linker;

use super::{FUEL, HostState, RuntimeError, ValuePlugins, limited_store};
use crate::runtime::wasi;

mod bindings {
    wasmtime::component::bindgen!({
        path: "../../wit/value",
        world: "value-plugin",
        exports: { default: async },
    });
}

fn link(linker: &mut Linker<HostState>, ui: Interaction) -> wasmtime::Result<()> {
    let prompt = ui.clone();
    linker
        .root()
        .func_wrap_async("prompt", move |_, (label,): (String,)| {
            let ui = prompt.clone();
            Box::new(async move { Ok((ui.ask(Question::Prompt(label)).await?,)) })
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
            Box::new(async move { Ok((ui.ask(Question::Confirm(message)).await? == "yes",)) })
        })?;
    linker
        .root()
        .func_wrap_async("review-edit", move |mut store, (candidate,): (String,)| {
            let ui = ui.clone();
            Box::new(async move {
                if ui.ask(Question::Review(candidate.clone())).await? != "yes" {
                    return Err(wasmtime::Error::msg("Edit cancelled"));
                }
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
        ui: Interaction,
    ) -> Result<String, RuntimeError> {
        let (plugin, ty) = self.resolve(kind)?;
        let local = id
            .strip_prefix(&format!("{}.", plugin.metadata.name))
            .filter(|name| ty.commands.iter().any(|command| command.name == *name))
            .ok_or(RuntimeError::Invalid("command unavailable for this type"))?;
        self.parse(kind, text)?;
        let component = plugin.compiled.component();
        let mut linker = Linker::new(component.engine());
        link(&mut linker, ui.clone())?;
        wasi::link(&mut linker, component)?;
        let mut store = limited_store(component.engine())?;
        store.set_fuel(FUEL)?;
        store.fuel_async_yield_interval(Some(100_000))?;
        let instance = linker.instantiate_async(&mut store, component).await?;
        let bindings = bindings::ValuePlugin::new(&mut store, &instance)?;
        let candidate = bindings
            .ardent_value_commands()
            .call_run_command(&mut store, local, &ty.name, text)
            .await?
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
            && ui
                .ask(Question::Review(candidate.clone()))
                .await
                .map_err(|e| RuntimeError::Value(e.to_string()))?
                != "yes"
        {
            return Err(RuntimeError::Value("Edit cancelled".into()));
        }
        Ok(candidate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::value::ValuePlugin;
    use std::task::{Context, Poll, Waker};

    #[test]
    fn guest_resumes_in_place_and_cannot_replace_a_reviewed_date() -> Result<(), RuntimeError> {
        let mut providers = ValuePlugins::default();
        providers.insert(ValuePlugin::compile(
            include_bytes!("../../../tests/components/test-command.wasm"),
            None,
            "datetime",
            "0.1.0",
        )?);
        for name in ["Ada", "substitute", "cancel", "decline"] {
            let ui = Interaction::default();
            let mut run = Box::pin(providers.run_command(
                "datetime.DateTime",
                "datetime.nextDate",
                "2028-02-28",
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
                        Question::Prompt(_) => name,
                        Question::Result(_) => "",
                        Question::Confirm(_) => "yes",
                        Question::Review(_) if name == "decline" => "no",
                        Question::Review(_) => "yes",
                    };
                    questions.push(question);
                    if name == "cancel" {
                        ui.cancel();
                    }
                    ui.respond(response.into());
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
            if name == "Ada" {
                assert_eq!(result?, "2028-02-29");
            } else {
                assert!(result.is_err());
            }
        }
        Ok(())
    }
}
