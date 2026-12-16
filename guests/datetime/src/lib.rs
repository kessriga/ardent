use jiff::civil::Date;

use ardent_value_bindings::exports::ardent::value::commands::{self, ArgumentValue, Command};
use ardent_value_bindings::exports::ardent::value::provider::{
    Declaration, Field, Guest, Instance, Metadata,
};

struct Datetime;

#[cfg(target_arch = "wasm32")]
ardent_value_bindings::export!(Datetime with_types_in ardent_value_bindings);

const TYPE: &str = "DateTime";
const INVALID: &str = "Enter a valid date in YYYY-MM-DD format.";

fn date(kind: &str, text: &str) -> Result<Date, String> {
    if kind != TYPE {
        return Err(format!("Unknown type {kind}"));
    }
    let parsed = text.parse::<Date>().map_err(|_| INVALID)?;
    if text.len() != 10 || parsed.to_string() != text {
        return Err(INVALID.into());
    }
    Ok(parsed)
}

fn value(text: String, time: Option<String>) -> Instance {
    Instance {
        fields: vec![Some(text.clone()), time],
        text,
    }
}

impl commands::Guest for Datetime {
    fn describe_commands() -> Vec<Command> {
        [("nextDate", "Next date"), ("previousDate", "Previous date")]
            .map(|(name, title)| Command {
                kind: TYPE.into(),
                name: name.into(),
                title: title.into(),
                #[cfg(feature = "interactive-test")]
                arguments: if name == "previousDate" {
                    vec![commands::Argument {
                        name: "days".into(),
                        kind: commands::ArgumentType::Integer,
                    }]
                } else {
                    vec![]
                },
                #[cfg(not(feature = "interactive-test"))]
                arguments: vec![],
            })
            .into()
    }

    fn run_command(
        name: String,
        kind: String,
        value: String,
        arguments: Vec<ArgumentValue>,
    ) -> Result<String, String> {
        match (name.as_str(), arguments.as_slice()) {
            #[cfg(feature = "interactive-test")]
            ("previousDate", [ArgumentValue::Integer(1)]) => (),
            #[cfg(feature = "interactive-test")]
            ("previousDate", _) => return Err("Expected one day".into()),
            (_, []) => (),
            _ => return Err("Unexpected arguments".into()),
        }
        let input = Self::parse(kind.clone(), value)?;
        let candidate = Self::apply(kind, name, input)?.text;
        #[cfg(all(feature = "interactive-test", target_arch = "wasm32"))]
        {
            use ardent_value_bindings as host;
            let name = host::prompt("Name");
            host::show_result(&format!("{name}: {candidate}"));
            if !host::confirm("Continue?") || !host::review_edit(&candidate) {
                return Err("Cancelled".into());
            }
            if name == "substitute" {
                return Ok("2030-01-01".into());
            }
        }
        Ok(candidate)
    }
}

#[cfg(not(feature = "interactive-test"))]
impl ardent_value_bindings::exports::ardent::value::defaults::Guest for Datetime {
    fn describe_defaults() -> Vec<(String, Option<String>)> {
        vec![(
            TYPE.into(),
            cfg!(feature = "fixed-default-test").then(|| "2028-02-29".into()),
        )]
    }
}

impl Guest for Datetime {
    fn describe() -> Metadata {
        Metadata {
            name: "datetime".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            types: vec![Declaration {
                name: TYPE.into(),
                hint: "YYYY-MM-DD".into(),
                property_base: Some("date-property".into()),
                fields: vec![
                    Field {
                        name: "date".into(),
                        required: true,
                    },
                    Field {
                        name: "time".into(),
                        required: false,
                    },
                ],
                operations: vec!["nextDate".into(), "previousDate".into()],
            }],
        }
    }

    fn parse(kind: String, text: String) -> Result<Instance, String> {
        date(&kind, &text)?;
        Ok(value(text, None))
    }

    fn apply(kind: String, operation: String, input: Instance) -> Result<Instance, String> {
        let [Some(day), time] = input.fields.as_slice() else {
            return Err(INVALID.into());
        };
        let current = date(&kind, day)?;
        let result = match operation.as_str() {
            "nextDate" => current.tomorrow(),
            "previousDate" => current.yesterday(),
            _ => return Err(format!("Unknown operation {operation}")),
        }
        .map_err(|_| "Date outside the four-digit year range")?;
        if result.year() < 0 {
            return Err("Date outside the four-digit year range".into());
        }
        Ok(value(result.to_string(), time.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(feature = "interactive-test"))]
    #[test]
    fn datetime_does_not_invent_a_date() {
        use ardent_value_bindings::exports::ardent::value::defaults::Guest as _;
        let expected = cfg!(feature = "fixed-default-test").then(|| "2028-02-29".into());
        assert_eq!(Datetime::describe_defaults(), [(TYPE.into(), expected)]);
        assert!(Datetime::parse(TYPE.into(), String::new()).is_err());
    }

    #[test]
    fn calendar_steps_preserve_time_and_reject_invalid_dates() -> Result<(), String> {
        for invalid in [
            "",
            "1900-02-29",
            "2028-2-9",
            "next Friday",
            "2028-02-29T09:30",
        ] {
            assert!(Datetime::parse(TYPE.into(), invalid.into()).is_err());
        }
        for (start, end) in [
            ("2028-02-28", "2028-02-29"),
            ("2028-02-29", "2028-03-01"),
            ("2028-12-31", "2029-01-01"),
        ] {
            for time in [None, Some("09:30".to_owned())] {
                let input = value(start.into(), time.clone());
                let next = Datetime::apply(TYPE.into(), "nextDate".into(), input.clone())?;
                assert_eq!(next.text, end);
                assert_eq!(next.fields[1], time);
                assert_eq!(
                    Datetime::apply(TYPE.into(), "previousDate".into(), next)?.fields,
                    input.fields
                );
            }
        }
        for (day, op) in [("0000-01-01", "previousDate"), ("9999-12-31", "nextDate")] {
            assert!(Datetime::apply(TYPE.into(), op.into(), value(day.into(), None)).is_err());
        }
        Ok(())
    }
}
