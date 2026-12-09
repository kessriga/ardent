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
    let mut templates = Vec::new();
    let mut prerequisites = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        if index < template_start {
            if by_name.get(row.name.as_str()) == Some(&index) {
                values.insert(row.name.clone(), row.value.clone());
            }
            continue;
        }
        let parsed = NameTemplate::parse(&row.value);
        let dependencies = parsed
            .as_ref()
            .into_iter()
            .flat_map(|template| template.references())
            .filter_map(|name| by_name.get(name)?.checked_sub(template_start))
            .collect();
        prerequisites.push(dependencies);
        templates.push(parsed);
    }
    let (ready, cyclic) = dependency_order(&prerequisites, &BTreeSet::new());
    let mut results = BTreeMap::new();
    for item in ready {
        let index = template_start + item;
        let result = templates[item]
            .as_ref()
            .map_err(ToString::to_string)
            .and_then(|template| template.render(label, &values).map_err(|e| e.to_string()));
        let field = &rows[index].name;
        if by_name.get(field.as_str()) == Some(&index)
            && let Ok(value) = &result
        {
            values.insert(field.clone(), value.clone());
        }
        results.insert(index, result);
    }
    for item in cyclic {
        results.insert(
            template_start + item,
            Err("cyclic string property reference".to_owned()),
        );
    }
    results
}

/// Resolve independent fields even if a separate dependency chain contains a cycle.
pub(super) fn dependency_order(
    prerequisites: &[Vec<usize>],
    dynamic: &BTreeSet<usize>,
) -> (Vec<usize>, Vec<usize>) {
    let mut users = vec![Vec::new(); prerequisites.len()];
    let mut counts = Vec::with_capacity(prerequisites.len());
    let mut ready = [VecDeque::new(), VecDeque::new()];
    for (i, dependencies) in prerequisites.iter().enumerate() {
        counts.push(dependencies.len());
        if dependencies.is_empty() {
            ready[usize::from(dynamic.contains(&i))].push_back(i);
        }
        for &prerequisite in dependencies {
            users[prerequisite].push(i);
        }
    }
    let mut ordered = Vec::with_capacity(counts.len());
    while let Some(i) = ready[0].pop_front().or_else(|| ready[1].pop_front()) {
        ordered.push(i);
        for &user in &users[i] {
            counts[user] -= 1;
            if counts[user] == 0 {
                ready[usize::from(dynamic.contains(&user))].push_back(user);
            }
        }
    }
    let cyclic = counts
        .into_iter()
        .enumerate()
        .filter_map(|(i, n)| (n != 0).then_some(i))
        .collect();
    (ordered, cyclic)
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
