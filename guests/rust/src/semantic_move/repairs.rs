use super::*;
use guest::semantic_move::{Repair, RepairKind};

fn path(module: &[String], item: &str) -> String {
    std::iter::once("crate")
        .chain(module.iter().map(String::as_str))
        .chain([item])
        .collect::<Vec<_>>()
        .join("::")
}

fn visibility(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .find(|n| n.kind() == "visibility_modifier")
}

fn scope(module: &[String], modifier: &str) -> Result<Option<Module>, String> {
    let mut access = module.to_vec();
    match modifier {
        "pub" => return Ok(None),
        "pub(crate)" => access.clear(),
        "pub(super)" => {
            access.pop().ok_or("Invalid parent visibility")?;
        }
        "" | "pub(self)" => {}
        other => {
            let name = other
                .strip_prefix("pub(in crate::")
                .and_then(|s| s.strip_suffix(')'))
                .ok_or("Cannot resolve relative Rust visibility")?;
            access = name.split("::").map(String::from).collect();
            if !module.starts_with(&access) {
                return Err("Visibility scope is not an ancestor".into());
            }
        }
    }
    Ok(Some(access))
}

fn required_access(module: &[String], uses: &[Module]) -> String {
    let mut common = module;
    for site in uses {
        common = &common[..common.iter().zip(site).take_while(|(a, b)| a == b).count()];
    }
    if common.len() == module.len() {
        String::new()
    } else if common.is_empty() {
        "pub(crate)".into()
    } else if common.len() + 1 == module.len() {
        "pub(super)".into()
    } else {
        format!("pub(in crate::{})", common.join("::"))
    }
}

fn qualified(node: Node<'_>) -> Node<'_> {
    let mut current = node;
    while let Some(parent) = current.parent().filter(|n| {
        matches!(n.kind(), "scoped_identifier" | "scoped_type_identifier")
            && n.child_by_field_name("name") == Some(current)
    }) {
        current = parent;
    }
    current
}

fn item_owner(node: Node<'_>) -> Option<Node<'_>> {
    ancestors(node).find(|n| {
        matches!(
            n.kind(),
            "function_item"
                | "const_item"
                | "static_item"
                | "type_item"
                | "enum_item"
                | "struct_item"
                | "trait_item"
                | "field_declaration"
        )
    })
}

impl Project {
    pub(super) fn check_access(&self, owner: &[String], caller: &[String]) -> Result<(), String> {
        let krate = &self.owner(&self.movement.selected.file)?.0;
        for i in 0..owner.len() {
            let decl = self
                .modules
                .get(&(krate.clone(), owner[..=i].to_vec()))
                .ok_or("Unknown Rust module")?;
            let file = &self.files[&decl.file];
            let public = visibility(file.node(decl)?).map_or("", |v| file.text(v));
            if scope(&owner[..i], public)?.is_some_and(|access| !caller.starts_with(&access)) {
                return Err(format!(
                    "Rust module {} is inaccessible from {}",
                    owner[..=i].join("::"),
                    caller.join("::")
                ));
            }
        }
        Ok(())
    }

    fn access_edit(
        &self,
        site: &Span,
        destination: &[String],
        uses: &[(Module, Span)],
        plan: &mut Plan,
    ) -> Result<(), String> {
        let file = &self.files[&site.file];
        let node = item_owner(file.node(site)?).ok_or("No declaration for visibility check")?;
        if node.kind() == "field_declaration" && ancestors(node).any(|p| p.kind() == "enum_variant")
        {
            return Ok(());
        }
        let old_owner = self.module(site)?;
        let modifier = visibility(node);
        let old = modifier.map_or("", |v| file.text(v));
        let Some(old_scope) = scope(&old_owner, old)? else {
            if inside(&self.movement.selected, site) && node.kind() != "field_declaration" {
                plan.warnings.push(format!(
                    "Public path {} changes. External callers may break.",
                    path(&old_owner, file.text(name(node)?))
                ));
            }
            return Ok(());
        };
        let mut required = uses.iter().map(|(m, _)| m.clone()).collect::<Vec<_>>();
        if !old.is_empty()
            && scope(destination, old).is_ok_and(|scope| scope.as_ref() == Some(&old_scope))
            && required.iter().all(|owner| owner.starts_with(&old_scope))
        {
            return Ok(());
        }
        if !old.is_empty() && old != "pub(self)" {
            required.push(old_scope)
        }
        let new = required_access(destination, &required);
        if old == new || new.is_empty() && old == "pub(self)" {
            return Ok(());
        }
        let evidence = uses
            .iter()
            .find(|(module, _)| !module.starts_with(destination))
            .map_or(site, |(_, location)| location);
        let start = node.start_byte() as u32;
        let range = modifier.map_or(
            Span {
                file: site.file.clone(),
                start,
                end: start,
            },
            |n| span(&site.file, n),
        );
        let text = if old.is_empty() && !new.is_empty() {
            format!("{new} ")
        } else {
            new.clone()
        };
        let access = |s: &str| {
            if s.is_empty() {
                "private".to_owned()
            } else {
                s.to_owned()
            }
        };
        let reason = format!(
            "{} from {} to {} for use in {} at byte {}",
            file.text(name(node)?),
            access(old),
            access(&new),
            evidence.file,
            evidence.start
        );
        plan.changes.push(Repair {
            kind: RepairKind::Visibility,
            site: range,
            text,
            reason,
            evidence: evidence.clone(),
        });
        Ok(())
    }

    fn path_edit(
        &self,
        site: &Span,
        module: &[String],
        label: &str,
        plan: &mut Plan,
    ) -> Result<(), String> {
        let file = &self.files[&site.file];
        let node = file.node(site)?;
        if file.text(node) != label {
            return Err(format!("Cannot verify alias {label} in {}", site.file));
        }
        let full = qualified(node);
        let text = path(module, label);
        if file.text(full) == text {
            return Ok(());
        }
        if ancestors(node).any(|n| n.kind() == "use_list") {
            return Err("Cannot safely split this grouped Rust import".into());
        }
        let range = span(&site.file, full);
        plan.changes.push(Repair {
            kind: RepairKind::Path,
            site: range,
            text,
            reason: format!("Keep {label} bound to its declaration"),
            evidence: site.clone(),
        });
        Ok(())
    }

    pub(super) fn repairs(&self, answers: &[Fact]) -> Result<Plan, String> {
        let selected = &self.movement.selected;
        let destination = self.destination()?;
        let source = &self.files[&selected.file];
        let item = source.item(selected.start, selected.end)?;
        let id = name(item)?;
        let label = source.text(id);
        let mut plan = Plan {
            changes: Vec::new(),
            warnings: Vec::new(),
        };
        let mut dependencies = BTreeMap::new();
        let mut imports = Vec::new();
        for answer in answers {
            let site = &answer.question.site;
            match answer.question.kind {
                QueryKind::References => {
                    let main = site.start as usize == id.start_byte();
                    let mut uses = Vec::new();
                    for observed in &answer.locations {
                        if inside(site, observed) {
                            continue;
                        }
                        let internal = inside(selected, observed);
                        let caller = if internal {
                            destination.clone()
                        } else {
                            self.module(observed)?
                        };
                        if self.owner(&observed.file)?.0 != self.owner(&selected.file)?.0 {
                            return Err("Reference in another Rust crate".into());
                        }
                        self.check_access(&destination, &caller)?;
                        uses.push((caller.clone(), observed.clone()));
                        if !main {
                            continue;
                        }
                        let file = &self.files[&observed.file];
                        let node = file.node(observed)?;
                        if internal && qualified(node) == node {
                            continue;
                        }
                        if qualified(node) == node
                            && (caller == destination
                                || answer.locations.iter().any(|other| {
                                    other.file == observed.file
                                        && self.module(other).is_ok_and(|m| m == caller)
                                        && file.node(other).is_ok_and(|n| {
                                            ancestors(n).any(|p| p.kind() == "use_declaration")
                                        })
                                }))
                        {
                            continue;
                        }
                        self.path_edit(observed, &destination, label, &mut plan)?;
                    }
                    if main || source.node(site)?.kind() == "field_identifier" {
                        self.access_edit(site, &destination, &uses, &mut plan)?
                    }
                }
                QueryKind::Definition | QueryKind::Declaration => {
                    let [binding] = answer.locations.as_slice() else {
                        return Err(format!(
                            "Unresolved or ambiguous use at {} byte {}",
                            site.file, site.start
                        ));
                    };
                    if inside(selected, binding) {
                        continue;
                    }
                    let file = self
                        .files
                        .get(&binding.file)
                        .ok_or_else(|| format!("Cannot verify dependency in {}", binding.file))?;
                    let target = file.node(binding)?;
                    let owner = self.module(binding)?;
                    self.check_access(&owner, &destination)?;
                    let Some(decl) = item_owner(target) else {
                        continue;
                    };
                    let token = source.node(site)?;
                    if token.kind() == "field_identifier"
                        && let Some(trait_node) = ancestors(decl).find(|n| n.kind() == "trait_item")
                    {
                        let trait_name = file.text(name(trait_node)?);
                        if scope(&owner, visibility(trait_node).map_or("", |v| file.text(v)))?
                            .is_some_and(|access| !destination.starts_with(&access))
                        {
                            return Err(format!(
                                "Trait {trait_name} is inaccessible at the destination"
                            ));
                        }
                        let import = path(&owner, trait_name);
                        let body = ancestors(token)
                            .find(|n| {
                                n.kind() == "block" && n.start_byte() >= selected.start as usize
                            })
                            .ok_or("Cannot limit the dependency import to a moved block")?;
                        let at = (body.start_byte() + 1) as u32;
                        let key = (at, import.clone());
                        if owner != destination && !imports.contains(&key) {
                            imports.push(key);
                            plan.changes.push(Repair {
                                kind: RepairKind::DependencyImport,
                                site: Span {
                                    file: selected.file.clone(),
                                    start: at,
                                    end: at,
                                },
                                text: format!("use {import} as _;\n"),
                                reason: format!(
                                    "Keep trait method {} in scope",
                                    source.text(token)
                                ),
                                evidence: site.clone(),
                            });
                        }
                        continue;
                    }
                    let implementation = ancestors(decl).find(|p| p.kind() == "impl_item");
                    // Trait implementations inherit access from the trait. Inherent members have their own grants.
                    if implementation.is_some_and(|p| p.child_by_field_name("trait").is_some()) {
                        continue;
                    }
                    if implementation.is_none()
                        && decl.kind() != "field_declaration"
                        && (owner != destination || qualified(token) != token)
                    {
                        self.path_edit(site, &owner, file.text(name(decl)?), &mut plan)?;
                    }
                    dependencies
                        .entry((binding.file.clone(), decl.start_byte()))
                        .or_insert((binding, site, owner));
                }
            }
        }
        for (_, (binding, site, owner)) in dependencies {
            self.access_edit(
                binding,
                &owner,
                &[(destination.clone(), site.clone())],
                &mut plan,
            )?;
        }
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn least_accessible_ancestor() {
        let engine = vec!["app".into(), "engine".into()];
        let control = vec!["app".into(), "control".into()];
        assert_eq!(required_access(&engine, &[control]), "pub(super)");
        assert_eq!(
            required_access(&engine, &[vec!["outer".into()]]),
            "pub(crate)"
        );
        assert_eq!(required_access(&engine, &[]), "");
    }
}
