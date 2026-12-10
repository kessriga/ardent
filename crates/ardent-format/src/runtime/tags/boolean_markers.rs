use std::collections::BTreeMap;

use ardent_core::tags::{DeclaredType, FormatTag, MemberDefinition, ValueType};

use super::{CALL_FUEL, MAX_SOURCE_BYTES, Runtime, RuntimeError, spend};

wasmtime::component::bindgen!({ path: "../../wit", world: "boolean-markers" });
use exports::ardent::format::boolean_property_markers::Marker;

impl Runtime {
    pub(super) fn add_boolean_markers(
        &mut self,
        format: &str,
        tags: &mut BTreeMap<String, FormatTag>,
    ) -> Result<(), RuntimeError> {
        let declarations = self.call(|i| {
            if i.component
                .get_export_index(
                    &mut i.store,
                    None,
                    "ardent:format/boolean-property-markers@0.1.0",
                )
                .is_none()
            {
                return Ok(Vec::new());
            }
            let bindings = BooleanMarkers::new(&mut i.store, &i.component)?;
            i.prepare()?;
            i.store.set_fuel(CALL_FUEL)?;
            bindings
                .ardent_format_boolean_property_markers()
                .call_markers(&mut i.store)
        })?;
        let mut budget = MAX_SOURCE_BYTES;
        for entry in declarations {
            spend(
                &mut budget,
                size_of::<Marker>() + entry.owner.len() + entry.property.len() + entry.token.len(),
            )?;
            let tag = tags
                .get_mut(&format!("{format}.{}", entry.owner))
                .ok_or(RuntimeError::Invalid("unknown Boolean marker owner"))?;
            register(tag, entry)?;
        }
        Ok(())
    }
}

fn register(tag: &mut FormatTag, entry: Marker) -> Result<(), RuntimeError> {
    if !matches!(
        tag.properties.get(&entry.property),
        Some(
            MemberDefinition::Type(ValueType::Boolean)
                | MemberDefinition::Detailed {
                    kind: DeclaredType::Plain(ValueType::Boolean),
                    ..
                }
        )
    ) || !valid_marker(&entry.token)
    {
        return Err(RuntimeError::Invalid(
            "expected a Boolean property and one marker keyword",
        ));
    }
    if tag
        .boolean_markers
        .insert(entry.property, entry.token)
        .is_some()
    {
        return Err(RuntimeError::Invalid("duplicate Boolean property marker"));
    }
    Ok(())
}

fn valid_marker(token: &str) -> bool {
    token
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphabetic)
        && token
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declarations_require_one_keyword_per_boolean_member() -> Result<(), RuntimeError> {
        let marker = |property: &str, token: &str| Marker {
            owner: "argument".to_owned(),
            property: property.to_owned(),
            token: token.to_owned(),
        };
        let mut tag = FormatTag {
            properties: [
                (
                    "enabled".to_owned(),
                    MemberDefinition::Type(ValueType::Boolean),
                ),
                ("name".to_owned(), MemberDefinition::Type(ValueType::String)),
            ]
            .into_iter()
            .collect(),
            ..FormatTag::default()
        };
        for token in ["", " mut", "mut ", "x=y", "x y", "1mut"] {
            assert!(register(&mut tag, marker("enabled", token)).is_err());
        }
        assert!(register(&mut tag, marker("name", "flag")).is_err());
        assert!(register(&mut tag, marker("undeclared", "flag")).is_err());
        register(&mut tag, marker("enabled", "flag"))?;
        assert!(register(&mut tag, marker("enabled", "different")).is_err());
        Ok(())
    }
}
