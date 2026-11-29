//! A stored view that reads the project through both host imports.

use ardent_view_guest as guest;
use guest::ardent::plugin::{
    host,
    types::{Field, PluginInfo, Value},
};
use guest::exports::ardent::plugin::{inline_properties, stored};

pub struct Probe;

#[cfg(target_arch = "wasm32")]
guest::export!(Probe with_types_in guest);

fn text<'a>(fields: &'a [Field], name: &str) -> Option<&'a str> {
    fields.iter().find_map(|field| match &field.value {
        Value::Text(value) if field.name == name => Some(value.as_str()),
        _ => None,
    })
}

impl stored::Guest for Probe {
    fn info() -> PluginInfo {
        PluginInfo {
            name: "test-view".into(),
            version: env!("CARGO_PKG_VERSION").into(),
        }
    }

    fn check(mut fields: Vec<Field>) -> Result<Vec<Field>, String> {
        fields.retain(|f| {
            !matches!(
                f.name.as_str(),
                "last-label" | "last-parent" | "link-summary"
            )
        });
        if let Some(file) = text(&fields, "file")
            && let Some(outline) = host::outline_of(file)
            && let Some(node) = outline.nodes.last()
        {
            fields.push(Field {
                name: "last-label".into(),
                value: Value::Text(node.label.clone()),
            });
            if let Some(index) = node.parent {
                fields.push(Field {
                    name: "last-parent".into(),
                    value: Value::Number(index.into()),
                });
            }
        }
        if let Some(target) = text(&fields, "target")
            && let Some(link) = host::backlinks(target).into_iter().next()
        {
            fields.push(Field {
                name: "link-summary".into(),
                value: Value::Text(link.summary),
            });
        }
        if let Some(expected) = text(&fields, "expect-label")
            && Some(expected) != text(&fields, "last-label")
        {
            return Err("unexpected outline label".into());
        }
        Ok(fields)
    }

    fn summary(fields: Vec<Field>) -> String {
        if text(&fields, "summary-error").is_some() {
            std::process::abort();
        }
        let mut value = text(&fields, "text").unwrap_or_default().to_owned();
        if let Some(target) = text(&fields, "summary-target")
            && let Some(link) = host::backlinks(target).into_iter().next()
        {
            value.push_str(&link.summary);
        }
        value
    }
}

impl inline_properties::Guest for Probe {
    fn properties(
        fields: Vec<Field>,
        _: String,
        _: Vec<inline_properties::Property>,
    ) -> Vec<inline_properties::Property> {
        <Self as stored::Guest>::check(fields)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|f| {
                let value = match f.value {
                    Value::Text(value) => value,
                    Value::Number(number) => number.to_string(),
                    _ => return None,
                };
                Some(inline_properties::Property {
                    name: f.name,
                    value,
                    inline: true,
                })
            })
            .collect()
    }
}
