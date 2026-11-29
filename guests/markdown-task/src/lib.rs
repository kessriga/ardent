//! Stored deadlines for Markdown checkbox items.

use ardent_view_guest as guest;
use guest::editable;

use editable::exports::ardent::plugin::property_edits;
use guest::ardent::plugin::types::{Field, PluginInfo, Value};
use guest::exports::ardent::plugin::{inline_properties, stored};
use inline_properties::Property;
use jiff::civil::Date;

pub struct MarkdownTask;

#[cfg(target_arch = "wasm32")]
guest::export!(MarkdownTask with_types_in guest);
#[cfg(target_arch = "wasm32")]
editable::export!(MarkdownTask with_types_in editable);

impl stored::Guest for MarkdownTask {
    fn info() -> PluginInfo {
        PluginInfo {
            name: "markdown-task".into(),
            version: env!("CARGO_PKG_VERSION").into(),
        }
    }

    fn check(fields: Vec<Field>) -> Result<Vec<Field>, String> {
        if fields
            .iter()
            .any(|field| field.name == "deadline" && !matches!(field.value, Value::Text(_)))
        {
            return Err("deadline must be text".into());
        }
        Ok(fields)
    }

    fn summary(fields: Vec<Field>) -> String {
        deadline(fields).map_or_else(String::new, |value| format!("deadline: {value}"))
    }
}

fn deadline(fields: Vec<Field>) -> Option<String> {
    fields
        .into_iter()
        .find_map(|field| match (field.name.as_str(), field.value) {
            ("deadline", Value::Text(value)) => Some(value),
            _ => None,
        })
}

impl inline_properties::Guest for MarkdownTask {
    fn properties(fields: Vec<Field>, format: String, source: Vec<Property>) -> Vec<Property> {
        if format != "markdown"
            || !source.iter().any(|property| {
                property.name == "checked" && matches!(property.value.as_str(), "true" | "false")
            })
        {
            return Vec::new();
        }
        deadline(fields)
            .map(|value| Property {
                name: "deadline".into(),
                value,
                inline: true,
            })
            .into_iter()
            .collect()
    }
}

impl property_edits::Guest for MarkdownTask {
    fn bindings(
        fields: Vec<Field>,
        format: String,
        source: Vec<Property>,
    ) -> Vec<property_edits::Binding> {
        if <Self as inline_properties::Guest>::properties(fields, format, source).is_empty() {
            return Vec::new();
        }
        vec![property_edits::Binding {
            row: 0,
            field_name: "deadline".into(),
        }]
    }

    fn validate(field_name: String, draft: String) -> Result<String, String> {
        if field_name != "deadline" {
            return Err("unknown editable field".into());
        }
        if draft.len() == 10
            && draft
                .parse::<Date>()
                .is_ok_and(|date| date.to_string() == draft)
        {
            Ok(draft)
        } else {
            Err("Enter a valid date in YYYY-MM-DD format.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inline_properties::Guest as _;
    use property_edits::Guest as _;
    use stored::Guest as _;

    #[test]
    fn validates_calendar_dates_only_when_editing() -> Result<(), String> {
        for date in ["2028-02-29", "2000-02-29", "2026-12-04"] {
            assert_eq!(
                MarkdownTask::validate("deadline".into(), date.into())?,
                date
            );
        }
        for invalid in [
            "1900-02-29",
            "2026-02-29",
            "2026-04-31",
            "2026-2-4",
            "next Friday",
            "",
        ] {
            assert!(MarkdownTask::validate("deadline".into(), invalid.into()).is_err());
        }
        let existing = vec![field(Value::Text("next Friday".into()))];
        assert_eq!(
            MarkdownTask::summary(MarkdownTask::check(existing)?),
            "deadline: next Friday"
        );
        Ok(())
    }

    fn field(value: Value) -> Field {
        Field {
            name: "deadline".into(),
            value,
        }
    }

    #[test]
    fn validates_and_preserves_optional_deadline_text() -> Result<(), String> {
        assert!(MarkdownTask::check(vec![])?.is_empty());
        let text = MarkdownTask::check(vec![field(Value::Text("2026-12-01".into()))])?;
        assert_eq!(MarkdownTask::summary(text), "deadline: 2026-12-01");
        assert!(MarkdownTask::check(vec![field(Value::Number(20261201.0))]).is_err());
        Ok(())
    }

    #[test]
    fn only_markdown_checkboxes_with_deadlines_contribute_a_row() {
        for (format, checked, has_deadline, visible) in [
            ("markdown", Some("false"), true, true),
            ("markdown", Some("true"), true, true),
            ("markdown", Some("true"), false, false),
            ("markdown", None, true, false),
            ("markdown", Some("unknown"), true, false),
            ("rust", Some("true"), true, false),
        ] {
            let source = checked.map(|value| Property {
                name: "checked".into(),
                value: value.into(),
                inline: true,
            });
            let fields = has_deadline.then(|| field(Value::Text("2026-12-01".into())));
            let rows = MarkdownTask::properties(
                fields.into_iter().collect(),
                format.into(),
                source.into_iter().collect(),
            );
            assert_eq!(rows.len(), usize::from(visible));
            if let Some(row) = rows.first() {
                assert_eq!(
                    (row.name.as_str(), row.value.as_str(), row.inline),
                    ("deadline", "2026-12-01", true)
                );
            }
        }
    }
}
