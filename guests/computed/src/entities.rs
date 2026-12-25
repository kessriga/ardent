//! The checker, lookup calls and bound action arguments share one declaration catalog.
use crate::bindings::ardent::computed::types::{Atom, Declaration, EntityKind, Scope, Usage};
use cel::common::decls::Signature;
use cel::common::types::{CelList, CelMap, CelMapKey, CelString, CelStruct, STRING_TYPE, Type};
use cel::common::value::{CowVal, Val};
use cel::{Env, ExecutionError};
use serde_json::Value as Json;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

pub(super) const NODE: &str = "ardent.Node";
pub(super) const KINDS: [(EntityKind, &str); 3] = [
    (EntityKind::Property, "property"),
    (EntityKind::Tag, "tag"),
    (EntityKind::Action, "action"),
];

enum Reference<'a> {
    Name(&'a str),
    Binding(&'a str),
}

pub(super) fn type_name(kind: EntityKind) -> &'static str {
    match kind {
        EntityKind::Property => "ardent.Property",
        EntityKind::Tag => "ardent.Tag",
        EntityKind::Action => "ardent.Action",
    }
}

#[derive(Debug, Default)]
pub(super) struct Catalog {
    entries: Vec<Declaration>,
    bindings: Vec<(String, String)>,
    arguments: BTreeMap<String, (EntityKind, bool)>,
    receiver: Mutex<BTreeMap<String, String>>,
}

impl Catalog {
    pub fn from_scope(scope: Option<&mut Scope>) -> Self {
        let mut catalog = Self::default();
        let Some(scope) = scope else { return catalog };
        catalog.entries = std::mem::take(&mut scope.declarations);
        catalog.entries.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        catalog.bindings = std::mem::take(&mut scope.bindings);
        catalog.bindings.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        if let Usage::Precondition(args) = &scope.purpose {
            for (name, ty) in args {
                if let Atom::Entity(kind) = ty.item {
                    catalog.arguments.insert(name.clone(), (kind, ty.is_list));
                }
            }
        }
        catalog
    }

    fn named(&self, name: &str) -> impl Iterator<Item = &Declaration> {
        let first = self.entries.partition_point(|d| d.name.as_str() < name);
        self.entries[first..]
            .iter()
            .take_while(move |d| d.name == name)
    }

    pub fn is_symbol(&self, key: &str) -> bool {
        let Some((root, member)) = key.split_once('.') else {
            return false;
        };
        // The current receiver supplies self.<member> when the lookup runs.
        if root == "self" && !member.contains('.') {
            return true;
        }
        !root.starts_with('@')
            && !root.starts_with("self:")
            && !matches!(
                root,
                "node"
                    | "entity"
                    | "children"
                    | "descendants"
                    | "arguments"
                    | "this"
                    | "ardent"
                    | "now"
                    | "today"
            )
            && self.named(key).next().is_some()
    }

    pub fn register(self: &Arc<Self>, env: &mut Env) -> Result<(), String> {
        env.add_type(Type::new_struct_type(NODE))
            .map_err(|e| e.to_string())?;
        for (kind, name) in KINDS {
            env.add_type(Type::new_struct_type(type_name(kind)))
                .map_err(|e| e.to_string())?;
            let catalog = Arc::clone(self);
            env.add_overload_with(
                name,
                &format!("{name}(string)"),
                Signature::new(vec![STRING_TYPE]).returns(Type::new_struct_type(type_name(kind))),
                move |args| {
                    let key = args
                        .first()
                        .and_then(|v| v.downcast_ref::<CelString>())
                        .ok_or_else(|| {
                            ExecutionError::function_error(name, "expected a qualified name")
                        })?;
                    catalog
                        .resolve(kind, Reference::Name(key.inner()))
                        .map(CowVal::owned)
                },
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    // Overloads belong to the compiled environment. Replace the entire receiver before
    // decoding arguments so both the argument and property() see the same declarations.
    pub fn bind_declarations(&self, input: Option<Json>) -> Result<(), String> {
        let declarations = input
            .map(serde_json::from_value)
            .transpose()
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
        *self
            .receiver
            .lock()
            .map_err(|_| "cannot bind receiver declarations")? = declarations;
        Ok(())
    }

    fn resolve(
        &self,
        kind: EntityKind,
        reference: Reference<'_>,
    ) -> Result<CelStruct<'static>, ExecutionError> {
        let (key, binding) = match reference {
            Reference::Binding(id) => (id, Some(id)),
            Reference::Name(name) if kind == EntityKind::Property => {
                let id = super::lookup(&self.bindings, name).map(String::as_str);
                (id.unwrap_or(name), id)
            }
            Reference::Name(name) => (name, None),
        };
        if kind == EntityKind::Property {
            let declarations = self.receiver.lock().map_err(|_| {
                ExecutionError::function_error(type_name(kind), "cannot read receiver declarations")
            })?;
            if declarations.contains_key(key) {
                return Ok(Self::entity(kind, key, &[]));
            }
            if let Some((name, id)) = binding
                .and_then(|id| id.strip_prefix("self:"))
                .and_then(|id| id.split_once('.'))
                .and_then(|(_, name)| declarations.get_key_value(&format!("self.{name}")))
                && id == key
            {
                return Ok(Self::entity(kind, name, &[]));
            }
        }
        let mut entries = self.named(key).filter(|d| d.kind == kind);
        let Some(declaration) = entries.next() else {
            return Err(ExecutionError::function_error(
                type_name(kind),
                format!("unknown declaration {key}"),
            ));
        };
        if entries.next().is_some() {
            return Err(ExecutionError::function_error(
                type_name(kind),
                format!("ambiguous declaration {key}"),
            ));
        }
        Ok(Self::entity(kind, key, &declaration.metadata))
    }

    pub(super) fn named_entity(kind: EntityKind, key: &str) -> CelStruct<'static> {
        let mut entity = CelStruct::new(type_name(kind).into());
        entity.add_field_value(
            "qualified_name".into(),
            CowVal::owned(CelString::from(key.to_owned())),
        );
        entity.add_field_value(
            "name".into(),
            CowVal::owned(CelString::from(
                key.rsplit('.').next().unwrap_or(key).to_owned(),
            )),
        );
        entity
    }

    fn entity(kind: EntityKind, key: &str, metadata: &[(String, String)]) -> CelStruct<'static> {
        let mut entity = Self::named_entity(kind, key);
        let props: HashMap<_, Box<dyn Val>> = metadata
            .iter()
            .map(|(k, v)| {
                (
                    CelMapKey::from(k.clone()),
                    Box::new(CelString::from(v.clone())) as Box<dyn Val>,
                )
            })
            .collect();
        entity.add_field_value("properties".into(), CowVal::owned(CelMap::from(props)));
        entity
    }

    pub fn argument(
        &self,
        name: &str,
        value: &Json,
    ) -> Result<Option<Box<dyn Val>>, ExecutionError> {
        let invalid = || ExecutionError::function_error("arguments", format!("invalid {name}"));
        let (kind, list, value) = if let Some(&(kind, list)) = self.arguments.get(name) {
            (kind, list, value)
        } else if let Some(entity) = value.get("\0ardent-entity") {
            // A set-property value carries its own type because the signature declares it as dyn.
            let kind = KINDS
                .iter()
                .find(|(_, label)| entity == *label)
                .ok_or_else(invalid)?
                .0;
            let value = value.get("value").ok_or_else(invalid)?;
            (kind, value.is_array(), value)
        } else {
            return Ok(None);
        };
        let one = |v: &Json| -> Result<Box<dyn Val>, ExecutionError> {
            let key = v.as_str().ok_or_else(invalid)?;
            let key = match kind {
                EntityKind::Action => key.strip_prefix('@').map_or(key, |action| {
                    action.split_once(' ').map_or(action, |(name, _)| name)
                }),
                EntityKind::Tag => key.strip_prefix('#').unwrap_or(key),
                EntityKind::Property => key,
            };
            Ok(Box::new(self.resolve(kind, Reference::Binding(key))?))
        };
        if list {
            let values = value
                .as_array()
                .ok_or_else(invalid)?
                .iter()
                .map(one)
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Some(Box::new(CelList::from(values))))
        } else {
            one(value).map(Some)
        }
    }
}
