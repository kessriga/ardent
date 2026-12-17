use super::*;
use crate::actions::names;
use ardent_rust_project::{self as cargo, TargetKind};

impl File {
    fn is_conditional(&self) -> bool {
        *self
            .conditional
            .get_or_init(|| conditional(self, self.tree.root_node()))
    }
}

fn conditional(file: &File, node: Node<'_>) -> bool {
    let attributes = std::iter::successors(node.prev_named_sibling(), |n| n.prev_named_sibling())
        .take_while(|n| {
            matches!(
                n.kind(),
                "attribute_item" | "line_comment" | "block_comment"
            )
        });
    let body = node.child_by_field_name("body").unwrap_or(node);
    attributes
        .filter(|n| n.kind() == "attribute_item")
        .chain(
            body.named_children(&mut body.walk())
                .filter(|n| n.kind() == "inner_attribute_item"),
        )
        .any(|n| matches!(file.attribute_name(n), Some("cfg" | "cfg_attr")))
}

pub(super) fn imports(file: &File, tree: Node<'_>, label: &str) -> bool {
    import_names(tree).any(|id| names::same(file.text(id), label))
}

pub(super) fn import_names(tree: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    let mut pending = vec![tree];
    std::iter::from_fn(move || {
        while let Some(node) = pending.pop() {
            let binding = match node.kind() {
                "use_as_clause" => node.child_by_field_name("alias"),
                "scoped_use_list" => {
                    pending.extend(node.child_by_field_name("list"));
                    continue;
                }
                "use_list" => {
                    pending.extend(node.named_children(&mut node.walk()));
                    continue;
                }
                "self" => node
                    .parent()
                    .and_then(|list| list.parent())
                    .and_then(|scope| scope.child_by_field_name("path"))
                    .map(|path| name(path).unwrap_or(path)),
                _ => Some(name(node).unwrap_or(node)),
            };
            if binding.is_some() {
                return binding;
            }
        }
        None
    })
}

impl Project {
    pub(super) fn load_modules(&mut self, files: Vec<Document>) -> Result<(), String> {
        let targets = cargo::targets(files.iter().map(|d| (d.file.as_str(), d.text.as_str())))
            .map_err(|error| error.to_string())?;
        for Document { file, text } in files {
            if file.ends_with(".rs") {
                let tree = guest::parse_tree(&tree_sitter_rust::LANGUAGE.into(), text.as_bytes())
                    .map_err(|e| e.to_string())?;
                self.files.insert(
                    file,
                    File {
                        text,
                        tree,
                        conditional: OnceCell::new(),
                        imports: RefCell::default(),
                    },
                );
            }
        }
        self.binaries = targets
            .iter()
            .filter(|(_, t)| t.kind == TargetKind::Binary)
            .map(|(path, _)| path.clone())
            .collect();
        let roots = targets
            .iter()
            .filter(|(_, t)| matches!(t.kind, TargetKind::Library | TargetKind::Binary))
            .map(|(path, _)| path.clone())
            .collect();
        self.discover_modules(roots)?;
        for (file, target) in targets {
            if matches!(target.kind, TargetKind::Auxiliary | TargetKind::BuildScript)
                && self.owners.contains_key(&file)
            {
                return Err(format!("Ambiguous Rust module ownership for {file}"));
            }
        }
        Ok(())
    }

    fn discover_modules(&mut self, roots: BTreeSet<String>) -> Result<(), String> {
        let mut stack = Vec::new();
        for file in roots {
            if self.files.contains_key(&file) {
                let dir = file
                    .rsplit_once('/')
                    .map_or(String::new(), |(dir, _)| format!("{dir}/"));
                stack.push((file.clone(), file, Module::new(), dir))
            }
        }
        while let Some((file, krate, module, dir)) = stack.pop() {
            if self
                .owners
                .insert(file.clone(), (krate.clone(), module.clone()))
                .is_some()
            {
                return Err(format!("Ambiguous Rust module ownership for {file}"));
            }
            let source = &self.files[&file];
            let mut bodies = vec![(source.tree.root_node(), module, dir)];
            while let Some((body, path, base)) = bodies.pop() {
                let mut cursor = body.walk();
                'children: for child in body
                    .named_children(&mut cursor)
                    .filter(|n| n.kind() == "mod_item")
                {
                    let mut preceding = child.prev_named_sibling();
                    while let Some(attr) = preceding.filter(|a| {
                        matches!(
                            a.kind(),
                            "attribute_item" | "line_comment" | "block_comment"
                        )
                    }) {
                        if attr.kind() == "attribute_item"
                            && source.attribute_name(attr) == Some("path")
                        {
                            // The worker independently checks shared files across all target roots.
                            self.overridden.insert(krate.clone(), file.clone());
                            continue 'children;
                        }
                        preceding = attr.prev_named_sibling();
                    }
                    let local = source.text(name(child)?);
                    let mut full = path.clone();
                    full.push(local.into());
                    if self
                        .modules
                        .insert((krate.clone(), full.clone()), span(&file, child))
                        .is_some()
                    {
                        return Err(format!("Duplicate Rust module {local}"));
                    }
                    let prefix = format!("{base}{local}/");
                    if let Some(inline) = child.child_by_field_name("body") {
                        bodies.push((inline, full, prefix))
                    } else {
                        let mut candidates =
                            [format!("{base}{local}.rs"), format!("{prefix}mod.rs")]
                                .into_iter()
                                .filter(|c| self.files.contains_key(c));
                        if let Some(candidate) = candidates.next() {
                            if candidates.next().is_some() {
                                return Err(format!("Ambiguous Rust module file for {local}"));
                            }
                            stack.push((candidate, krate.clone(), full, prefix))
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn check_module_conditions(&self, path: &[String]) -> Result<(), String> {
        let krate = &self.owner(&self.movement.selected.file)?.0;
        for depth in 1..=path.len() {
            let site = self
                .modules
                .get(&(krate.clone(), path[..depth].to_vec()))
                .ok_or("Unknown Rust module")?;
            let file = &self.files[&site.file];
            if conditional(file, file.node(site)?) || file.is_conditional() {
                return Err(format!(
                    "Cannot verify conditional Rust module {}",
                    path[..depth].join("::")
                ));
            }
        }
        Ok(())
    }

    pub(super) fn check_destination(&self) -> Result<(), String> {
        if self.owner(&self.movement.selected.file)?.0
            != self.owner(&self.movement.destination.file)?.0
        {
            return Err("Move requires a destination in the same Rust crate".into());
        }
        let target = self.destination()?;
        let source = self.module(&self.movement.selected)?;
        for (path, site) in [
            (&source, &self.movement.selected),
            (&target, &self.movement.destination),
        ] {
            self.check_module_conditions(path)?;
            let file = &self.files[&site.file];
            if file.is_conditional() {
                return Err(format!(
                    "Cannot verify conditional compilation in {}",
                    site.file
                ));
            }
        }
        let selected = &self.movement.selected;
        let syntax = &self.files[&selected.file];
        let item = syntax.item(selected.start, selected.end)?;
        let label = syntax.text(name(item)?);
        if relocation::function_owner(item).is_none()
            && relocation::trait_owner(item).is_none()
            && source.is_empty()
            && self.binaries.contains(&selected.file)
            && item.kind() == "function_item"
            && names::same(label, "main")
        {
            return Err("Cannot move a binary entry point out of its crate root".into());
        }
        if item.kind() == "struct_item"
            && let Some(fields) = item
                .child_by_field_name("body")
                .filter(|n| n.kind() == "ordered_field_declaration_list")
        {
            // Positional fields have no declaration identifier to bind a visibility repair to.
            for (index, field) in fields
                .children_by_field_name("type", &mut fields.walk())
                .enumerate()
            {
                let modifier =
                    crate::properties::tuple_field_modifier(field).map_or("", |n| syntax.text(n));
                let old = repairs::scope(&source, modifier)?;
                if old != repairs::scope(&target, modifier)? {
                    return Err(format!(
                        "Cannot verify access to tuple field {label}.{index} at the destination"
                    ));
                }
            }
        }
        let destination = &self.files[&self.movement.destination.file];
        let at = self.movement.insertion as usize;
        let body = if at == destination.text.len() {
            destination.tree.root_node()
        } else {
            let leaf = destination
                .tree
                .root_node()
                .descendant_for_byte_range(at, at + 1)
                .ok_or("Missing insertion site")?;
            ancestors(leaf)
                .find(|n| n.kind() == "declaration_list")
                .ok_or("Expected inline Rust module")?
        };
        let from = relocation::function_owner(item).or_else(|| relocation::trait_owner(item));
        let to = body
            .parent()
            .filter(|p| relocation::inherent(*p) || relocation::trait_block(*p));
        match (from, to) {
            (Some(a), Some(b)) => {
                if a.kind() != b.kind()
                    || relocation::inherent(a) != relocation::inherent(b)
                    || (selected.file == self.movement.destination.file && a == b)
                    || conditional(syntax, a)
                    || conditional(destination, b)
                    || !inside(
                        &self.movement.destination,
                        &span(&self.movement.destination.file, b),
                    )
                    || at + 1 != body.end_byte()
                {
                    return Err("Invalid or conditional Rust member destination".into());
                }
            }
            (None, None)
                if target != source && body.parent().is_none_or(|p| p.kind() == "mod_item") => {}
            (None, None) => {
                return Err("Use sibling placement in the current Rust module".into());
            }
            _ => {
                return Err(
                    "An inherent function must move between inherent implementations".into(),
                );
            }
        }
        let mut cursor = body.walk();
        if body.named_children(&mut cursor).any(|n| {
            name(n).is_ok_and(|id| names::same(destination.text(id), label))
                || n.kind() == "use_declaration"
                    && n.child_by_field_name("argument")
                        .is_some_and(|tree| imports(destination, tree, label))
        }) {
            return Err(format!("The destination already declares {label}"));
        }
        drop(cursor);
        Ok(())
    }
    pub(super) fn owner(&self, file: &str) -> Result<&(String, Module), String> {
        let owner = self
            .owners
            .get(file)
            .ok_or_else(|| format!("Cannot establish crate and module ownership of {file}"))?;
        if let Some(source) = self.overridden.get(&owner.0) {
            return Err(format!(
                "Cannot establish Rust module ownership with a path override in {source}"
            ));
        }
        Ok(owner)
    }
    pub(super) fn module(&self, site: &Span) -> Result<Module, String> {
        let mut parts = self.owner(&site.file)?.1.clone();
        let file = &self.files[&site.file];
        let mut inline = ancestors(file.node(site)?)
            .filter(|n| n.kind() == "mod_item")
            .map(|n| name(n).map(|id| file.text(id).to_owned()))
            .collect::<Result<Vec<_>, _>>()?;
        inline.reverse();
        parts.extend(inline);
        Ok(parts)
    }
    pub(super) fn same_module(&self) -> Result<bool, String> {
        Ok(self.module(&self.movement.selected)? == self.destination()?)
    }

    pub(super) fn destination(&self) -> Result<Module, String> {
        let file = &self.movement.destination.file;
        let at = self.movement.insertion;
        if at as usize == self.files[file].text.len() {
            return Ok(self.owner(file)?.1.clone());
        }
        self.module(&Span {
            file: file.clone(),
            start: at,
            end: at + 1,
        })
    }
}
