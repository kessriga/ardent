//! Supply typed local and prototype contributions to the metered evaluator.
use std::collections::BTreeMap;

use ardent_core::project_tags::TagResults;
use ardent_core::tags::{RangeValue, TagDefinitions, ValueType};
use ardent_core::view::FieldValue;
use ardent_format::{CelEngine, ValuePlugins};
use serde_json::{Value, json};

pub(crate) fn inputs(
    defs: &TagDefinitions,
    base: &str,
    tags: &[String],
    key: &str,
    kind: ValueType,
    local: Option<&Option<FieldValue>>,
) -> Value {
    let own = local.and_then(Option::as_ref);
    let replace = local
        .cloned()
        .unwrap_or_else(|| defs.replacement_value(base, tags, key));
    let union = kind
        .item_type()
        .and_then(|_| defs.union_value(base, tags, key, kind, own));
    let encode = |value: Option<&FieldValue>| match (kind, value) {
        (ValueType::Range, Some(FieldValue::Text(text))) => text
            .parse::<RangeValue>()
            .map(|r| json!(r.start..r.end))
            .unwrap_or_default(),
        (ValueType::Plugin(id), Some(FieldValue::Text(text))) => {
            json!({"\0ardent-value":[key,id.as_str(),text]})
        }
        _ => json!(value),
    };
    json!({"value":encode(own),"replace":encode(replace.as_ref()),"union":union})
}

pub(crate) fn tag_results(defs: &TagDefinitions, values: &ValuePlugins) -> TagResults {
    let mut results = TagResults::new();
    let mut engine = None;
    let mut programs = BTreeMap::new();
    let mut fuel = 240_000_000;
    for (owner, key, def, text) in defs.project_formulas() {
        let Some(kind) = def.kind() else { continue };
        let program = programs.entry(text.to_owned()).or_insert_with(|| {
            let engine = engine
                .get_or_insert_with(|| CelEngine::new(None).map_err(|error| error.to_string()));
            engine.as_ref().map_err(Clone::clone).and_then(|e| {
                e.with_values(values.clone())
                    .compile(&text)
                    .map_err(|error| error.to_string())
            })
        });
        for receiver in defs
            .tag_names()
            .filter(|id| *id == owner || defs.matches_tag(id, &[], owner))
        {
            let local = defs
                .local_tag_field_value(receiver, &key)
                .cloned()
                .map(|value| Some(value.into()))
                .or_else(|| {
                    defs.owned_empty_tag_fields(receiver)?
                        .contains(&key)
                        .then_some(None)
                });
            let input = json!({"this":inputs(defs,receiver,&[],&key,kind,local.as_ref())});
            let result = program
                .as_mut()
                .map_err(|e| e.clone())
                .and_then(|program| {
                    program
                        .evaluate_with_functions(&input.to_string(), &mut fuel, None, kind)
                        .map_err(|e| e.to_string())
                })
                .and_then(|result| match &result {
                    None if def.required => Err("a value is required".into()),
                    Some(value) if def.parse(value).is_none() => {
                        Err(format!("result does not satisfy {kind}"))
                    }
                    _ => Ok(result),
                });
            results
                .entry(receiver.into())
                .or_default()
                .insert(key.clone(), result);
        }
    }
    results
}
