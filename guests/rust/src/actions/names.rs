use syn::{Ident, ItemUse, UseTree};
use tree_sitter::Node;
use unicode_normalization::UnicodeNormalization;

pub(super) fn check(
    container: Node<'_>,
    source: &[u8],
    child: &str,
    name: &str,
) -> Result<(), String> {
    check_members(
        container.named_children(&mut container.walk()),
        source,
        child,
        name,
    )
}

pub(crate) fn check_parameter_rename(
    parameter: Node<'_>,
    source: &[u8],
    name: &str,
) -> Result<(), String> {
    let parameters = parameter
        .parent()
        .filter(|owner| owner.kind() == "parameters")
        .ok_or("Cannot locate the parameter list")?;
    check_members(
        parameters
            .named_children(&mut parameters.walk())
            .filter(|member| *member != parameter),
        source,
        "parameter",
        name,
    )
}

fn check_members<'tree>(
    members: impl Iterator<Item = Node<'tree>>,
    source: &[u8],
    child: &str,
    name: &str,
) -> Result<(), String> {
    let item = match child {
        "fn" | "const" | "static" => Some(Namespace::Value),
        "mod" | "struct" | "enum" | "union" | "type" | "trait" => Some(Namespace::Type),
        _ => None,
    };
    for member in members {
        let taken = if let Some(namespace) = item {
            if member.kind() == "use_declaration" {
                import_conflicts(member, source, namespace, name)?
            } else {
                namespace.includes(member) && named(member, source, name)
            }
        } else {
            match (child, member.kind()) {
                ("parameter", "parameter" | "variadic_parameter") => member
                    .child_by_field_name("pattern")
                    .is_some_and(|pattern| binds(pattern, source, name)),
                ("macro", "macro_definition")
                | ("generic", "type_parameter" | "lifetime_parameter" | "const_parameter")
                | ("field", "field_declaration")
                | ("variant", "enum_variant") => named(member, source, name),
                _ => false,
            }
        };
        if taken {
            return Err(format!("name {name} is already in use in this block"));
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Namespace {
    Type,
    Value,
}

impl Namespace {
    fn includes(self, node: Node<'_>) -> bool {
        match self {
            Self::Value => match node.kind() {
                "function_item" | "function_signature_item" | "const_item" | "static_item" => true,
                "struct_item" => node
                    .child_by_field_name("body")
                    .is_none_or(|n| n.kind() == "ordered_field_declaration_list"),
                _ => false,
            },
            Self::Type => matches!(
                node.kind(),
                "mod_item"
                    | "struct_item"
                    | "enum_item"
                    | "union_item"
                    | "type_item"
                    | "associated_type"
                    | "trait_item"
            ),
        }
    }
}

pub(crate) fn same(a: &str, b: &str) -> bool {
    a.strip_prefix("r#")
        .unwrap_or(a)
        .nfc()
        .eq(b.strip_prefix("r#").unwrap_or(b).nfc())
}

fn named(node: Node<'_>, source: &[u8], name: &str) -> bool {
    node.child_by_field_name("name")
        .and_then(|n| n.utf8_text(source).ok())
        .is_some_and(|n| same(n, name))
}

fn binds(pattern: Node<'_>, source: &[u8], name: &str) -> bool {
    match pattern.kind() {
        "identifier" | "shorthand_field_identifier" => {
            pattern.utf8_text(source).is_ok_and(|s| same(s, name))
        }
        "field_pattern" => pattern
            .child_by_field_name("pattern")
            .or_else(|| pattern.child_by_field_name("name"))
            .is_some_and(|p| binds(p, source, name)),
        "tuple_pattern"
        | "tuple_struct_pattern"
        | "struct_pattern"
        | "slice_pattern"
        | "captured_pattern"
        | "or_pattern"
        | "reference_pattern"
        | "ref_pattern"
        | "mut_pattern" => {
            let constructor = pattern.child_by_field_name("type");
            pattern
                .named_children(&mut pattern.walk())
                .any(|p| Some(p) != constructor && binds(p, source, name))
        }
        _ => false,
    }
}

fn module_scope(mut node: Node<'_>) -> Node<'_> {
    while let Some(parent) = node.parent() {
        if node.kind() == "declaration_list" && parent.kind() == "mod_item" {
            break;
        }
        node = parent;
    }
    node
}

fn import_conflicts(
    member: Node<'_>,
    source: &[u8],
    namespace: Namespace,
    name: &str,
) -> Result<bool, String> {
    let import = parse_import(member, source)?;
    Ok(imported_name(
        &import.tree,
        &mut Vec::new(),
        name,
        &|path, original| {
            let Some(original) = original else {
                return false;
            };
            if original == "self" {
                return namespace == Namespace::Type;
            }
            let scope = import.leading_colon.is_none().then(|| module_scope(member));
            let scope = scope.and_then(|scope| {
                path.iter().try_fold(scope, |scope, part| {
                    resolve_module(scope, &part.to_string(), source)
                })
            });
            import_uses_namespace(scope, &original.to_string(), source, namespace)
        },
    ))
}

fn parse_import(member: Node<'_>, source: &[u8]) -> Result<ItemUse, String> {
    syn::parse_str(member.utf8_text(source).map_err(|e| e.to_string())?)
        .map_err(|e| format!("cannot read import: {e}"))
}

fn imported_name<'a>(
    tree: &'a UseTree,
    path: &mut Vec<&'a Ident>,
    name: &str,
    matches: &impl Fn(&[&Ident], Option<&Ident>) -> bool,
) -> bool {
    let (original, alias) = match tree {
        UseTree::Path(branch) => {
            path.push(&branch.ident);
            let found = imported_name(&branch.tree, path, name, matches);
            path.pop();
            return found;
        }
        UseTree::Group(group) => {
            return group
                .items
                .iter()
                .any(|tree| imported_name(tree, path, name, matches));
        }
        UseTree::Glob(_) => return matches(path, None),
        UseTree::Name(binding) => (&binding.ident, None),
        UseTree::Rename(binding) => (&binding.ident, Some(&binding.rename)),
    };
    let bound = if original == "self" {
        path.last().copied().unwrap_or(original)
    } else {
        original
    };
    same(&alias.unwrap_or(bound).to_string(), name) && matches(path, Some(original))
}

fn resolve_module<'a>(scope: Node<'a>, part: &str, source: &[u8]) -> Option<Node<'a>> {
    match part {
        "self" => Some(scope),
        "super" => scope.parent()?.parent().map(module_scope),
        "crate" => None,
        _ => scope
            .named_children(&mut scope.walk())
            .find(|n| n.kind() == "mod_item" && named(*n, source, part))?
            .child_by_field_name("body"),
    }
}

fn import_uses_namespace(
    scope: Option<Node<'_>>,
    original: &str,
    source: &[u8],
    namespace: Namespace,
) -> bool {
    // An external or re-exported name can occupy either namespace.
    let mut resolved = false;
    if let Some(scope) = scope {
        for item in scope.named_children(&mut scope.walk()) {
            if item.kind() == "use_declaration"
                && parse_import(item, source).is_ok_and(|import| {
                    imported_name(&import.tree, &mut Vec::new(), original, &|_, _| true)
                })
            {
                return true;
            }
            if !named(item, source, original) {
                continue;
            }
            if namespace.includes(item) {
                return true;
            }
            resolved |= Namespace::Value.includes(item) || Namespace::Type.includes(item);
        }
    }
    !resolved
}
