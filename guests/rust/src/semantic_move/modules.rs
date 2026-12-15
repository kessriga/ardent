use super::*;
use crate::actions::names;
use toml_edit::Document as Manifest;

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
    match tree.kind() {
        "use_as_clause" => tree
            .child_by_field_name("alias")
            .is_some_and(|n| names::same(file.text(n), label)),
        "scoped_use_list" => tree
            .child_by_field_name("list")
            .is_some_and(|list| imports(file, list, label)),
        "use_list" => tree
            .named_children(&mut tree.walk())
            .any(|child| imports(file, child, label)),
        "self" => tree
            .parent()
            .and_then(|list| list.parent())
            .and_then(|scope| scope.child_by_field_name("path"))
            .is_some_and(|path| imports(file, path, label)),
        _ => names::same(file.text(name(tree).unwrap_or(tree)), label),
    }
}

fn auto_binary(path: &str) -> Option<&str> {
    let path = path.strip_prefix("src/bin/")?;
    let name = path
        .strip_suffix("/main.rs")
        .or_else(|| path.strip_suffix(".rs"))?;
    (!name.is_empty() && !name.starts_with('.') && !name.contains('/')).then_some(name)
}

impl Project {
    fn cargo_roots(&mut self, dir: &str, text: String) -> Result<Option<String>, String> {
        let manifest = Manifest::parse(text).map_err(|e| format!("{dir}Cargo.toml: {e}"))?;
        let table = manifest.as_table();
        let Some(package) = table.get("package") else {
            return Ok(None);
        };
        let auto = package.get("autobins").and_then(|v| v.as_bool()) != Some(false);
        let mut implicit = BTreeSet::new();
        if let Some(bins) = table.get("bin").and_then(|v| v.as_array_of_tables()) {
            for bin in bins {
                if let Some(path) = bin.get("path").and_then(|v| v.as_str()) {
                    self.binaries.insert(format!("{dir}{path}"));
                } else if let Some(name) = bin.get("name").and_then(|v| v.as_str()) {
                    implicit.insert(name);
                }
            }
        }
        let package_name = package.get("name").and_then(|v| v.as_str());
        for file in self.files.keys() {
            let Some(path) = file.strip_prefix(dir) else {
                continue;
            };
            let name = if path == "src/main.rs" {
                package_name
            } else {
                auto_binary(path)
            };
            if name.is_some_and(|name| auto || implicit.contains(name)) {
                self.binaries.insert(file.clone());
            }
        }
        let lib = table.get("lib");
        if lib.is_none() && package.get("autolib").and_then(|v| v.as_bool()) == Some(false) {
            return Ok(None);
        }
        let path = lib
            .and_then(|t| t.get("path"))
            .and_then(|v| v.as_str())
            .unwrap_or("src/lib.rs");
        Ok(Some(format!("{dir}{path}")))
    }

    pub(super) fn load_modules(&mut self, files: Vec<Document>) -> Result<(), String> {
        let mut manifests = Vec::new();
        for Document { file, text } in files {
            if let Some(dir) = file.strip_suffix("Cargo.toml") {
                manifests.push((dir.to_owned(), text));
            } else if file.ends_with(".rs") {
                let tree = guest::parse_tree(&tree_sitter_rust::LANGUAGE.into(), text.as_bytes())
                    .map_err(|e| e.to_string())?;
                self.files.insert(file, File { text, tree });
            }
        }
        let mut roots = BTreeSet::new();
        for (dir, text) in manifests {
            roots.extend(self.cargo_roots(&dir, text)?);
        }
        roots.extend(self.binaries.iter().cloned());
        self.discover_modules(roots)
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
                for child in body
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
                            return Err(format!(
                                "Cannot establish Rust module ownership with a path override in {file}"
                            ));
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
            if conditional(file, file.node(site)?) || conditional(file, file.tree.root_node()) {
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
            if conditional(file, file.tree.root_node()) {
                return Err(format!(
                    "Cannot verify conditional compilation in {}",
                    site.file
                ));
            }
        }
        if target == source {
            return Err("Use sibling placement in the current Rust module".into());
        }
        let selected = &self.movement.selected;
        let syntax = &self.files[&selected.file];
        let item = syntax.item(selected.start, selected.end)?;
        let label = syntax.text(name(item)?);
        if source.is_empty()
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
        self.owners
            .get(file)
            .ok_or_else(|| format!("Cannot establish crate and module ownership of {file}"))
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
