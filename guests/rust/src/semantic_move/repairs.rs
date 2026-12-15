use super::*;
use crate::actions::names;
use guest::semantic_move::{ImportTarget, PathSyntax, Repair, RepairKind};

type Dependencies<'a> = BTreeMap<(String, usize), (&'a Span, &'a Span, Module)>;

const SEPARATOR: &str = "::";
const IMPORT: &str = "use";
const ANONYMOUS_ALIAS: &str = "as _";

fn path(module: &[String], item: &str) -> String {
    std::iter::once("crate")
        .chain(module.iter().map(String::as_str))
        .chain([item])
        .collect::<Vec<_>>()
        .join(SEPARATOR)
}

fn visibility(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .find(|n| n.kind() == "visibility_modifier")
}

pub(super) fn scope(module: &[String], modifier: &str) -> Result<Option<Module>, String> {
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
        format!("pub(in crate::{})", common.join(SEPARATOR))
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

fn module_body(node: Node<'_>) -> Option<Node<'_>> {
    ancestors(node).find(|n| {
        n.kind() == "source_file"
            || n.kind() == "declaration_list" && n.parent().is_some_and(|p| p.kind() == "mod_item")
    })
}

pub(super) fn source_import<'tree>(
    file: &File,
    token: Node<'tree>,
    label: &str,
) -> Option<Node<'tree>> {
    let body = module_body(token)?;
    body.named_children(&mut body.walk()).find(|n| {
        n.kind() == "use_declaration"
            && visibility(*n).is_none()
            && n.child_by_field_name("argument")
                .is_some_and(|tree| modules::imports(file, tree, label))
    })
}

fn has_glob(node: Node<'_>) -> bool {
    node.kind() == "use_wildcard" || node.named_children(&mut node.walk()).any(has_glob)
}

fn check_constructor(
    file: &File,
    item: Node<'_>,
    owner: &[String],
    destination: &[String],
) -> Result<(), String> {
    let Some(fields) = item
        .child_by_field_name("body")
        .filter(|n| n.kind() == "ordered_field_declaration_list")
    else {
        return Ok(());
    };
    for field in fields.children_by_field_name("type", &mut fields.walk()) {
        let modifier = crate::properties::tuple_field_modifier(field).map_or("", |v| file.text(v));
        if scope(owner, modifier)?.is_some_and(|path| !destination.starts_with(&path)) {
            return Err(format!(
                "Cannot access tuple constructor {} at the destination",
                file.text(name(item)?)
            ));
        }
    }
    Ok(())
}

fn is_struct_update(node: Node<'_>) -> bool {
    let Some(expr) = ancestors(node).find(|n| n.kind() == "struct_expression") else {
        return false;
    };
    expr.child_by_field_name("name")
        .is_some_and(|n| n.byte_range().contains(&node.start_byte()))
        && expr.child_by_field_name("body").is_some_and(|body| {
            body.named_children(&mut body.walk())
                .any(|n| n.kind() == "base_field_initializer")
        })
}

fn check_update(
    file: &File,
    item: Node<'_>,
    destination: &[String],
    caller: &[String],
) -> Result<(), String> {
    let Some(fields) = item.child_by_field_name("body") else {
        return Ok(());
    };
    for field in fields
        .named_children(&mut fields.walk())
        .filter(|n| n.kind() == "field_declaration")
    {
        let modifier = visibility(field).map_or("", |v| file.text(v));
        if scope(destination, modifier)?.is_some_and(|path| !caller.starts_with(&path)) {
            return Err(format!(
                "Cannot verify struct update access to field {}",
                file.text(name(field)?)
            ));
        }
    }
    Ok(())
}

// Inference can require access to a private type that never appears in the moved text.
fn check_dependency_types(
    file: &File,
    decl: Node<'_>,
    owner: &[String],
    destination: &[String],
) -> Result<(), String> {
    if destination.starts_with(owner) {
        return Ok(());
    }
    let mut pending = Vec::new();
    if let Some(result) = decl.child_by_field_name("return_type") {
        pending.push(("return type", result));
    }
    if let Some(parameters) = decl.child_by_field_name("parameters") {
        for param in parameters.named_children(&mut parameters.walk()) {
            if let Some(ty) = param.child_by_field_name("type") {
                pending.push(("parameter type", ty));
            }
        }
    }
    if let Some(ty) = decl.child_by_field_name("type") {
        pending.push(("dependency type", ty));
    }
    if pending.is_empty() {
        return Ok(());
    }
    let body = module_body(decl).ok_or("Cannot verify Rust result type owner")?;
    while let Some((kind, ty)) = pending.pop() {
        if ty.kind() != "type_identifier" {
            pending.extend(ty.named_children(&mut ty.walk()).map(|n| (kind, n)));
            continue;
        }
        let label = file.text(ty);
        let known = !ty
            .parent()
            .is_some_and(|n| n.kind() == "scoped_type_identifier")
            && body.named_children(&mut body.walk()).any(|n| {
                matches!(n.kind(), "struct_item" | "enum_item")
                    && name(n).is_ok_and(|id| names::same(file.text(id), label))
                    && scope(owner, visibility(n).map_or("", |v| file.text(v))).is_ok_and(
                        |access| access.is_none_or(|path| destination.starts_with(&path)),
                    )
            });
        if !known {
            return Err(format!(
                "Cannot verify access to {kind} {label} at the destination"
            ));
        }
    }
    Ok(())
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
                    owner[..=i].join(SEPARATOR),
                    caller.join(SEPARATOR)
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
            kind: RepairKind::Visibility("rust.vis-item.visibility".into()),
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

    fn repair_callers(
        &self,
        answer: &Fact,
        destination: &[String],
        plan: &mut Plan,
    ) -> Result<(), String> {
        let site = &answer.question.site;
        let selected = &self.movement.selected;
        let source = &self.files[&selected.file];
        let item = source.item(selected.start, selected.end)?;
        let id = name(item)?;
        let label = source.text(id);
        let main = site.start as usize == id.start_byte();
        let mut uses = Vec::new();
        for observed in &answer.locations {
            if inside(site, observed) {
                continue;
            }
            let internal = inside(selected, observed);
            let caller = if internal {
                destination.to_vec()
            } else {
                self.module(observed)?
            };
            if self.owner(&observed.file)?.0 != self.owner(&selected.file)?.0 {
                return Err("Reference in another Rust crate".into());
            }
            self.check_access(destination, &caller)?;
            uses.push((caller.clone(), observed.clone()));
            if !main {
                continue;
            }
            let file = &self.files[&observed.file];
            let node = file.node(observed)?;
            if item.kind() == "struct_item" && is_struct_update(node) {
                check_update(source, item, destination, &caller)?;
            }
            // Self follows the verified impl header, which stays in the original module.
            if file.text(node) == "Self" && ancestors(node).any(|n| n.kind() == "impl_item") {
                continue;
            }
            if internal && qualified(node) == node {
                continue;
            }
            if qualified(node) == node
                && (caller == destination
                    || answer.locations.iter().any(|other| {
                        other.file == observed.file
                            && self.module(other).is_ok_and(|m| m == caller)
                            && file
                                .node(other)
                                .is_ok_and(|n| ancestors(n).any(|p| p.kind() == "use_declaration"))
                    }))
            {
                continue;
            }
            self.path_edit(observed, destination, label, plan)?;
        }
        if main || source.node(site)?.kind() == "field_identifier" {
            self.access_edit(site, destination, &uses, plan)?
        }
        Ok(())
    }

    fn repair_import(&self, answer: &Fact, facts: &[Fact], plan: &mut Plan) -> Result<(), String> {
        let site = &answer.question.site;
        let file = &self.files[&site.file];
        let token = file.node(site)?;
        let label = file.text(token);
        let invalid = || format!("Cannot verify remaining uses of source import {label}");
        let import = source_import(file, token, label).ok_or_else(invalid)?;
        let argument = import.child_by_field_name("argument").ok_or_else(invalid)?;
        let target = name(argument).unwrap_or(argument);
        if !matches!(argument.kind(), "identifier" | "scoped_identifier")
            || file.text(target) != label
        {
            return Err(invalid());
        }
        let decl = facts
            .iter()
            .find(|f| {
                f.question.kind == QueryKind::Definition && f.question.site.start == site.start
            })
            .and_then(|f| f.locations.first())
            .ok_or_else(invalid)?;
        if inside(&self.movement.selected, decl) {
            return Ok(());
        }
        let source = self.module(site)?;
        let mut uncertain = false;
        for loc in &answer.locations {
            if inside(&self.movement.selected, loc)
                || inside(decl, loc)
                || inside(&span(&site.file, target), loc)
            {
                continue;
            }
            if loc.file == site.file && self.module(loc)? == source {
                let other = file.node(loc)?;
                if qualified(other) == other
                    && !ancestors(other).any(|n| n.kind() == "use_declaration")
                {
                    return Ok(());
                }
            }
            uncertain = true;
        }
        if uncertain {
            return Err(invalid());
        }
        let range = span(&site.file, import);
        if !plan.changes.iter().any(|c| inside(&range, &c.site)) {
            plan.changes.push(Repair {
                kind: RepairKind::RemoveImport(ImportTarget {
                    start: (target.start_byte() - import.start_byte()) as u32,
                    end: (target.end_byte() - import.start_byte()) as u32,
                }),
                site: range,
                text: String::new(),
                reason: format!("Remove the unused import of {label}"),
                evidence: site.clone(),
            });
        }
        Ok(())
    }

    fn repair_dependency<'a>(
        &self,
        answer: &'a Fact,
        destination: &[String],
        dependencies: &mut Dependencies<'a>,
        imports: &mut BTreeSet<(u32, String)>,
        plan: &mut Plan,
    ) -> Result<(), String> {
        let selected = &self.movement.selected;
        let site = &answer.question.site;
        let [binding] = answer.locations.as_slice() else {
            return Err(format!(
                "Unresolved or ambiguous use at {} byte {}",
                site.file, site.start
            ));
        };
        if inside(selected, binding) {
            return Ok(());
        }
        let file = self
            .files
            .get(&binding.file)
            .ok_or_else(|| format!("Cannot verify dependency in {}", binding.file))?;
        let target = file.node(binding)?;
        let owner = self.module(binding)?;
        self.check_access(&owner, destination)?;
        let Some(decl) = item_owner(target) else {
            return Ok(());
        };
        check_dependency_types(file, decl, &owner, destination)?;
        let token = self.files[&selected.file].node(site)?;
        if decl.kind() == "struct_item" && token.kind() == "identifier" {
            check_constructor(file, decl, &owner, destination)?;
        }
        if owner != self.module(selected)?
            && module_body(token).is_some_and(|body| {
                body.named_children(&mut body.walk()).any(|n| {
                    n.kind() == "use_declaration" && visibility(n).is_none() && has_glob(n)
                })
            })
        {
            return Err("Cannot verify remaining uses of a Rust glob import".into());
        }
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
            if source_import(&self.files[&selected.file], token, trait_name).is_some() {
                return Err(format!(
                    "Cannot verify remaining uses of trait import {trait_name}"
                ));
            }
            let import = path(&owner, trait_name);
            let body = ancestors(token)
                .find(|n| n.kind() == "block" && n.start_byte() >= selected.start as usize)
                .ok_or("Cannot limit the dependency import to a moved block")?;
            let at = (body.start_byte() + 1) as u32;
            let key = (at, import.clone());
            if owner != destination && imports.insert(key) {
                let end = IMPORT.len() + 1 + import.len();
                plan.changes.push(Repair {
                    kind: RepairKind::DependencyImport(ImportTarget {
                        start: (end - trait_name.len()) as u32,
                        end: end as u32,
                    }),
                    site: Span {
                        file: selected.file.clone(),
                        start: at,
                        end: at,
                    },
                    text: format!("{IMPORT} {import} {ANONYMOUS_ALIAS};\n"),
                    reason: format!(
                        "Keep trait method {} in scope",
                        self.files[&selected.file].text(token)
                    ),
                    evidence: site.clone(),
                });
            }
            return Ok(());
        }
        let implementation = ancestors(decl).find(|p| p.kind() == "impl_item");
        // Trait implementations inherit access from the trait. Inherent members have their own grants.
        if implementation.is_some_and(|p| p.child_by_field_name("trait").is_some()) {
            return Ok(());
        }
        if implementation.is_none()
            && decl.kind() != "field_declaration"
            && (owner != destination || qualified(token) != token)
        {
            let label = file.text(name(decl)?);
            let source = &self.files[&selected.file];
            if qualified(token) != token
                && let Some(first) = source.text(qualified(token)).split(SEPARATOR).next()
                && source_import(source, token, first).is_some()
            {
                return Err(format!("Cannot verify remaining uses of import {first}"));
            }
            self.path_edit(site, &owner, label, plan)?;
        }
        dependencies
            .entry((binding.file.clone(), decl.start_byte()))
            .or_insert((binding, site, owner));
        Ok(())
    }

    pub(super) fn repairs(&self, answers: &[Fact]) -> Result<Plan, String> {
        let destination = self.destination()?;
        let mut plan = Plan {
            syntax: PathSyntax {
                separator: SEPARATOR.into(),
                escape: "r#".into(),
                import_keyword: IMPORT.into(),
                anonymous_alias: ANONYMOUS_ALIAS.into(),
            },
            changes: Vec::new(),
            warnings: Vec::new(),
        };
        let mut dependencies = BTreeMap::new();
        let mut imports = BTreeSet::new();
        for answer in answers {
            match answer.question.kind {
                QueryKind::DependencyReferences => {
                    self.repair_import(answer, answers, &mut plan)?
                }
                QueryKind::References => self.repair_callers(answer, &destination, &mut plan)?,
                QueryKind::Definition | QueryKind::Declaration => self.repair_dependency(
                    answer,
                    &destination,
                    &mut dependencies,
                    &mut imports,
                    &mut plan,
                )?,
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
