use std::io;

use ardent_core::tags::{DISABLED_ACTIONS, MemberDefinition, PropertyDefinition, ValueType};
use serde_json::{Map, Value};

/// Rewrites only schema positions that carry a tag ID or a declaration-qualified key.
pub(super) struct Edit<'a> {
    pub old: &'a str,
    pub new: Option<&'a str>,
}

impl Edit<'_> {
    pub fn maps_key(&self, key: &str) -> bool {
        key.rsplit_once('.')
            .is_some_and(|(owner, _)| owner == self.old)
    }

    pub fn new_key(&self, key: &str) -> Option<String> {
        let (_, name) = key.rsplit_once('.')?;
        self.new.map(|owner| format!("{owner}.{name}"))
    }

    fn scalar(&self, value: &mut Value) -> bool {
        if value.as_str() != Some(self.old) {
            return true;
        }
        if let Some(new) = self.new {
            *value = new.into();
        }
        self.new.is_some()
    }

    pub fn tags(&self, items: &mut Value) {
        if let Some(items) = items.as_array_mut() {
            items.retain_mut(|item| match item.get_mut("tag") {
                Some(id) => self.scalar(id),
                None => self.scalar(item),
            });
        }
    }

    fn argument(&self, verb: &str, value: &mut Value) -> bool {
        match verb {
            "create" | "create-node" => self.scalar(value),
            "set" | "set-property" => {
                let Some(key) = value.as_str().filter(|key| self.maps_key(key)) else {
                    return true;
                };
                if let Some(next) = self.new_key(key) {
                    *value = next.into();
                    true
                } else {
                    false
                }
            }
            _ => true,
        }
    }

    pub fn actions(&self, actions: &mut Value) {
        if let Some(actions) = actions.as_array_mut() {
            actions.retain_mut(|action| {
                let Some(pair) = action.as_array_mut() else {
                    return true;
                };
                let [verb, arg] = pair.as_mut_slice() else {
                    return true;
                };
                self.argument(verb.as_str().unwrap_or_default(), arg)
            });
        }
    }

    pub fn member(&self, member: &mut Value) -> io::Result<()> {
        let parsed: MemberDefinition = serde_json::from_value(member.clone())?;
        if let Some(map) = member.as_object_mut() {
            if parsed.target_tag() == Some(self.old) {
                let kind = parsed
                    .declared_type()
                    .with_target_tag(self.new.unwrap_or_default())
                    .map_err(io::Error::other)?;
                let key = "type";
                map.remove("target-tag");
                map.insert(key.into(), serde_json::to_value(kind)?);
            }
            if let Some(value) = map.get_mut("default")
                && !self.value("default", Some(parsed.property_definition()), value)
            {
                map.remove("default");
            }
            if let Some(kind) = parsed.property_definition().kind()
                && let Some(values) = map.get_mut("allowed-values").and_then(Value::as_array_mut)
            {
                values.retain_mut(|value| self.typed_reference(kind.choice_kind(), value));
            }
        }
        Ok(())
    }

    fn typed_reference(&self, kind: ValueType, value: &mut Value) -> bool {
        match kind {
            ValueType::Tag => self.scalar(value),
            ValueType::Property => self.argument("set-property", value),
            ValueType::Action => {
                let Some((verb, target)) = value
                    .as_str()
                    .and_then(|s| s.strip_prefix('@'))
                    .and_then(|s| s.split_once(' '))
                else {
                    return true;
                };
                let mut argument = Value::from(target);
                if !self.argument(verb, &mut argument) {
                    return false;
                }
                if let Some(next) = argument.as_str().filter(|s| *s != target) {
                    *value = format!("@{verb} {next}").into();
                }
                true
            }
            _ => true,
        }
    }

    pub fn value(
        &self,
        key: &str,
        definition: Option<PropertyDefinition>,
        value: &mut Value,
    ) -> bool {
        if key == DISABLED_ACTIONS
            && let Some(actions) = value.as_array_mut()
        {
            let original_len = actions.len();
            actions.retain_mut(|item| {
                let Some((verb, arg)) = item.as_str().and_then(|s| s.split_once(' ')) else {
                    return true;
                };
                let mut replacement = Value::from(arg);
                if !self.argument(verb, &mut replacement) {
                    return false;
                }
                if let Some(new) = replacement.as_str().filter(|s| *s != arg) {
                    *item = format!("{verb} {new}").into();
                }
                true
            });
            return original_len == 0 || !actions.is_empty();
        }
        let kind = definition.as_ref().and_then(PropertyDefinition::kind);
        if key == "tags" || kind == Some(ValueType::TagList) {
            let had_items = value.as_array().is_some_and(|items| !items.is_empty());
            self.tags(value);
            return !(had_items
                && definition.is_some_and(|d| d.required)
                && value.as_array().is_some_and(Vec::is_empty));
        } else if kind == Some(ValueType::ActionList)
            && let Some(items) = value.as_array_mut()
        {
            let had_items = !items.is_empty();
            items.retain_mut(|item| self.typed_reference(ValueType::Action, item));
            return !(had_items && items.is_empty() && definition.is_some_and(|d| d.required));
        }
        kind.is_none_or(|k| self.typed_reference(k, value))
    }

    pub fn fields(
        &self,
        fields: &mut Map<String, Value>,
        definition: impl Fn(&str) -> Option<PropertyDefinition>,
    ) -> io::Result<()> {
        fields.retain(|key, value| self.value(key, definition(key), value));
        self.declaration_keys(fields)
    }

    pub fn declaration_keys(&self, entries: &mut Map<String, Value>) -> io::Result<()> {
        for (key, value) in std::mem::take(entries) {
            let key = if self.maps_key(&key) {
                self.new_key(&key)
            } else {
                Some(key)
            };
            if let Some(key) = key
                && entries.insert(key.clone(), value).is_some()
            {
                return Err(io::Error::other(format!(
                    "A saved value already uses {key}"
                )));
            }
        }
        Ok(())
    }

    pub fn declaration_list(&self, items: &mut Value) {
        if let Some(items) = items.as_array_mut() {
            items.retain_mut(|item| {
                let Some(key) = item.as_str().filter(|key| self.maps_key(key)) else {
                    return true;
                };
                if let Some(next) = self.new_key(key) {
                    *item = next.into();
                }
                self.new.is_some()
            });
        }
    }
}
