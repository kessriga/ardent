//! A use of a field or inferred type need not name the declaration at all.
use super::{
    Build, Model,
    coverage::{self, Interest},
    types::TypeCheck,
};
use crate::Access;
use hir::{Adt, Field, HasVisibility, Module, Variant};
use std::collections::HashMap;
use syntax::{AstNode, Edition, SyntaxNode, ast};

struct LostAccess {
    item: Option<Adt>,
    fields: Vec<Field>,
}

impl<'db> Model<'db> {
    fn path(&self, module: Module) -> Vec<String> {
        let db = self.sema.db;
        module
            .path_segments(db)
            .map(|name| name.display(db, Edition::Edition2024).to_string())
            .collect()
    }

    pub(super) fn type_access(
        &self,
        adt: Adt,
        previous: Option<&Access>,
    ) -> Result<Access, String> {
        let db = self.sema.db;
        let owner = adt.module(db);
        let ancestors = owner.path_to_root(db);
        let visibility = |def: &dyn HasVisibility| {
            ancestors
                .iter()
                .rev()
                .find(|&&scope| def.is_visible_from(db, scope))
                .map(|&scope| self.path(scope))
                .ok_or("Cannot establish Rust visibility")
        };
        let fields = match adt {
            Adt::Struct(s) => s.fields(db),
            _ => Vec::new(),
        };
        let mut access = Access {
            item: visibility(&adt)?,
            fields: Default::default(),
        };
        for field in &fields {
            let name = field.name(db).display(db, Edition::Edition2024).to_string();
            access.fields.insert(name, visibility(field)?);
        }
        if let Some(previous) = previous
            && (!access.item.is_empty() || access.fields.values().any(|path| !path.is_empty()))
        {
            self.check_consumers(adt, &fields, previous)?;
        }
        Ok(access)
    }

    fn check_consumers(&self, adt: Adt, fields: &[Field], previous: &Access) -> Result<(), String> {
        let db = self.sema.db;
        let krate = adt.module(db).krate(db);
        let mut losses = HashMap::new();
        for file in krate
            .modules(db)
            .into_iter()
            .filter_map(|m| m.as_source_file_id(db))
        {
            let tree = self.sema.parse(file);
            let path = self.project.path(file.file_id(db))?;
            for node in tree.syntax().descendants() {
                let kind = node.kind();
                if !(coverage::is_source(&node)
                    || ast::RecordPatField::can_cast(kind)
                    || ast::Expr::can_cast(kind))
                {
                    continue;
                }
                if coverage::inactive(&node, Build::of(file.file_id(db))) {
                    continue;
                }
                let scope = self.module(&node)?.nearest_non_block_module(db);
                let lost = losses
                    .entry(scope)
                    .or_insert_with(|| self.lost_access(scope, adt, fields, previous));
                if lost.item.is_some() || !lost.fields.is_empty() {
                    self.check_consumer(adt, lost, &node)
                        .map_err(|why| super::at(path, &node, why))?;
                }
            }
        }
        Ok(())
    }

    fn lost_access(
        &self,
        scope: Module,
        adt: Adt,
        fields: &[Field],
        previous: &Access,
    ) -> LostAccess {
        let db = self.sema.db;
        let path = self.path(scope);
        let item =
            (path.starts_with(&previous.item) && !adt.is_visible_from(db, scope)).then_some(adt);
        let fields = fields
            .iter()
            .copied()
            .filter(|field| {
                if field.is_visible_from(db, scope) {
                    return false;
                }
                let name = field.name(db).display(db, Edition::Edition2024).to_string();
                previous
                    .fields
                    .get(&name)
                    .is_none_or(|old| path.starts_with(old))
            })
            .collect();
        LostAccess { item, fields }
    }

    fn check_consumer(&self, adt: Adt, lost: &LostAccess, node: &SyntaxNode) -> Result<(), String> {
        let db = self.sema.db;
        self.check_source(node, Interest::Implicit)?;
        if let Some(field) = lost.fields.first() {
            if let Some(record) = ast::RecordExpr::cast(node.clone()) {
                let variant = self
                    .sema
                    .resolve_variant(record)
                    .ok_or("Cannot verify unresolved struct construction")?;
                if let Variant::Struct(s) = variant
                    && adt == Adt::Struct(s)
                {
                    return Err(format!(
                        "Cannot verify struct update access to field {}",
                        field.name(db).display(db, Edition::Edition2024)
                    ));
                }
            }
            let used = if let Some(read) = ast::FieldExpr::cast(node.clone()) {
                self.sema
                    .resolve_field(&read)
                    .ok_or("Cannot verify unresolved field access")?
                    .left()
            } else if let Some(pattern) = ast::RecordPatField::cast(node.clone()) {
                Some(
                    self.sema
                        .resolve_record_pat_field(&pattern)
                        .ok_or("Cannot verify unresolved field pattern")?
                        .0,
                )
            } else {
                None
            };
            if let Some(field) = used
                && lost.fields.contains(&field)
            {
                return Err(format!(
                    "Inaccessible Rust field {}",
                    field.name(db).display(db, Edition::Edition2024)
                ));
            }
        }
        if let Some(item) = lost.item
            && let Some(expr) = ast::Expr::cast(node.clone())
        {
            self.check_inferred_type(&expr, TypeCheck::LostAccess(item))?;
        }
        Ok(())
    }
}
