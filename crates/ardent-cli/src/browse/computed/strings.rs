//! Expand string properties in dependency order. Replacement text stays literal.
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ardent_core::config::NameTemplate;
use ardent_core::properties::Property;

pub(super) fn expand(
    label: &str,
    rows: &[Property],
    template_start: usize,
    legacy_text: Option<&str>,
    failed: &BTreeSet<String>,
) -> BTreeMap<usize, Result<String, String>> {
    let by_name: BTreeMap<_, _> = rows
        .iter()
        .enumerate()
        .filter(|(_, p)| !failed.contains(&p.name))
        .map(|(index, p)| (p.name.as_str(), index))
        .collect();
    let mut values = BTreeMap::new();
    if let Some(value) = legacy_text
        && !failed.contains("text")
        && !by_name.contains_key("text")
    {
        values.insert("text".into(), value.into());
    }
    let mut templates = BTreeMap::new();
    let mut users = vec![Vec::new(); rows.len()];
    let mut pending = vec![0; rows.len()];
    let mut ready = VecDeque::new();
    for (index, row) in rows.iter().enumerate() {
        if index < template_start {
            if by_name.get(row.name.as_str()) == Some(&index) {
                values.insert(row.name.clone(), row.value.clone());
            }
            continue;
        }
        let parsed = NameTemplate::parse(&row.value);
        if let Ok(template) = &parsed {
            for dependency in template.references().filter_map(|name| by_name.get(name)) {
                if *dependency >= template_start {
                    pending[index] += 1;
                    users[*dependency].push(index);
                }
            }
        }
        templates.insert(index, parsed);
        if pending[index] == 0 {
            ready.push_back(index);
        }
    }

    let mut results = BTreeMap::new();
    while let Some(index) = ready.pop_front() {
        let Some(template) = templates.remove(&index) else {
            continue;
        };
        let result = template.and_then(|template| template.render(label, &values));
        let field = &rows[index].name;
        if by_name.get(field.as_str()) == Some(&index)
            && let Ok(value) = &result
        {
            values.insert(field.clone(), value.clone());
        }
        results.insert(index, result.map_err(|error| error.to_string()));
        for &user in &users[index] {
            pending[user] -= 1;
            if pending[user] == 0 {
                ready.push_back(user);
            }
        }
    }
    for index in templates.into_keys() {
        results.insert(index, Err("cyclic string property reference".to_owned()));
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_can_reference_the_name_and_cycles_do_not_hide_independent_values() {
        let rows = [
            ("count", "$5"),
            ("status", "Now $name"),
            ("name", "$label [$count]"),
            ("left", "$right"),
            ("right", "$left"),
            ("other", "$$5"),
        ]
        .map(|(name, value)| Property {
            name: name.into(),
            value: value.into(),
            inline: true,
        });
        let values = expand("Pay $HOME", &rows, 1, None, &BTreeSet::new());
        assert!(!values.contains_key(&0));
        assert_eq!(values[&1].as_deref(), Ok("Now Pay $HOME [$5]"));
        assert_eq!(values[&2].as_deref(), Ok("Pay $HOME [$5]"));
        assert!(values[&3].is_err());
        assert!(values[&4].is_err());
        assert_eq!(values[&5].as_deref(), Ok("$5"));
    }
}
