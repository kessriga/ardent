use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use crate::value::{Binding, Scalar};
use crate::{
    Entity, Error, Field, Fields, Inheritance, MemberId, Property, Value, ValueType, Visit,
    WalkError, walk,
};

// One nested record can use four JSON containers. Leave room for the property envelope under Serde JSON's 128 limit.
const MAX_VALUE_DEPTH: usize = 31;

#[derive(Default)]
pub(crate) struct Validation<'a> {
    types: HashMap<&'a str, Rc<CheckedType<'a>>>,
    property_bases: HashSet<&'a str>,
}

#[derive(Clone)]
struct CheckedType<'a> {
    implementation: &'a dyn ValueType<Repr = Value>,
    order: Vec<Visit<'a>>,
    fields: BTreeMap<MemberId, &'a Field>,
}

/// One independent set of declarations. Insert forward references in any order before resolving.
#[derive(Default)]
pub struct Model {
    pub(crate) entities: BTreeMap<String, Entity>,
    types: BTreeMap<String, Box<dyn ValueType<Repr = Value>>>,
}

impl Model {
    /// Start with String, Integer, Number and Boolean. Use `default()` for an empty catalog.
    pub fn new() -> Self {
        let mut model = Self::default();
        model.bind("String", Scalar(String::new(), |_| true));
        model.bind("Integer", Scalar(0_i64, |_| true));
        model.bind("Number", Scalar(0_f64, |v| v.is_finite()));
        model.bind("Boolean", Scalar(false, |_| true));
        model
    }

    fn bind(&mut self, name: &str, implementation: impl ValueType) {
        self.entities.entry(name.into()).or_default();
        self.types.insert(
            name.into(),
            Box::new(Binding {
                name: name.into(),
                implementation,
            }),
        );
    }

    pub fn declare(&mut self, name: &str, entity: Entity) -> Result<(), Error> {
        if self.entities.contains_key(name) {
            return Err(Error::Duplicate(name.into()));
        }
        self.entities.insert(name.into(), entity);
        Ok(())
    }

    pub fn register(
        &mut self,
        name: &str,
        entity: Entity,
        implementation: impl ValueType,
    ) -> Result<(), Error> {
        self.declare(name, entity)?;
        self.bind(name, implementation);
        Ok(())
    }

    pub(crate) fn entity(&self, name: &str) -> Result<&Entity, Error> {
        self.entities
            .get(name)
            .ok_or_else(|| Error::Unknown(name.into()))
    }

    pub(crate) fn implementation(&self, kind: &str) -> Result<&dyn ValueType<Repr = Value>, Error> {
        self.types
            .get(kind)
            .map(Box::as_ref)
            .ok_or_else(|| Error::UnknownType(kind.into()))
    }

    pub(crate) fn order<'a>(&'a self, receiver: &'a str) -> Result<Vec<Visit<'a>>, Error> {
        let mut visits = walk(self.entity(receiver)?.parents(), |owner| {
            Ok(Some(self.entity(owner)?.parents().collect()))
        })
        .map_err(|e| match e {
            WalkError::Cycle(id) => Error::Cycle(id),
            WalkError::Lookup(e) => e,
        })?;
        visits.push(Visit {
            owner: receiver,
            via: receiver,
        });
        Ok(visits)
    }

    pub fn parse(&self, kind: &str, text: &str) -> Result<Value, Error> {
        let value = self.implementation(kind)?.parse(self, text)?;
        self.validate(kind, &value)?;
        Ok(value)
    }

    pub fn format(&self, value: &Value) -> Result<String, Error> {
        self.validate(value.kind(), value)?;
        self.implementation(value.kind())?.format(self, value)
    }

    /// Validate both inputs before comparing their concrete types and payloads.
    pub fn equal(&self, a: &Value, b: &Value) -> Result<bool, Error> {
        let mut checks = Validation::default();
        self.validate_at(a.kind(), a, MAX_VALUE_DEPTH, &mut checks)?;
        self.validate_at(b.kind(), b, MAX_VALUE_DEPTH, &mut checks)?;
        self.equal_validated(a, b)
    }

    pub(crate) fn equal_validated(&self, a: &Value, b: &Value) -> Result<bool, Error> {
        if a.kind() != b.kind() {
            return Ok(false);
        }
        self.implementation(a.kind())?.equal(self, a, b)
    }

    /// Only registered types are eligible, even if an ordinary tag lies on the same path.
    pub fn is_assignable(&self, expected: &str, actual: &str) -> Result<bool, Error> {
        Ok(self
            .assignable_type(expected, actual, &mut Validation::default())?
            .is_some())
    }

    fn assignable_type<'a>(
        &'a self,
        expected: &str,
        actual: &str,
        checks: &mut Validation<'a>,
    ) -> Result<Option<Rc<CheckedType<'a>>>, Error> {
        if expected == actual {
            return self.checked_type(actual, checks).map(Some);
        }
        self.implementation(expected)?;
        let ty = self.checked_type(actual, checks)?;
        Ok(ty.order.iter().any(|v| v.owner == expected).then_some(ty))
    }

    fn checked_type<'a>(
        &'a self,
        kind: &str,
        checks: &mut Validation<'a>,
    ) -> Result<Rc<CheckedType<'a>>, Error> {
        if let Some(ty) = checks.types.get(kind) {
            return Ok(Rc::clone(ty));
        }
        if let Some((name, _)) = self.types.get_key_value(kind) {
            let mut pending = vec![name.as_str()];
            while let Some(nested) = pending.pop() {
                // Recursive fields are legal. Only a cycle within a prototype walk is an error.
                if let Entry::Vacant(entry) = checks.types.entry(nested) {
                    entry.insert(Rc::new(self.check_type(nested, &mut pending)?));
                }
            }
        }
        checks
            .types
            .get(kind)
            .cloned()
            .ok_or_else(|| Error::UnknownType(kind.into()))
    }

    fn check_type<'a>(
        &'a self,
        kind: &'a str,
        pending: &mut Vec<&'a str>,
    ) -> Result<CheckedType<'a>, Error> {
        let implementation = self.implementation(kind)?;
        let order = self.order(kind)?;
        let mut fields = BTreeMap::new();
        let mut lists = BTreeMap::<&str, BTreeSet<(&str, &str)>>::new();
        for visit in &order {
            let entity = self.entity(visit.owner)?;
            for (name, field) in &entity.fields {
                fields.insert(MemberId::new(visit.owner, name), field);
                pending.push(field.kind.as_str());
            }
            let inherited = entity
                .parents()
                .filter_map(|p| lists.get(p))
                .flatten()
                .copied();
            let Some(ty) = self.types.get(visit.owner) else {
                // Ordinary tags pass list constraints through to the next registered type.
                let inherited = inherited.collect::<BTreeSet<_>>();
                if !inherited.is_empty() {
                    lists.insert(visit.owner, inherited);
                }
                continue;
            };
            let item = ty.item_type();
            let mut ancestors = HashSet::new();
            for (owner, required) in inherited {
                if let Some(item) = item {
                    if item == required {
                        continue;
                    }
                    if ancestors.is_empty() {
                        ancestors.extend(self.order(item)?.into_iter().map(|v| v.owner));
                    }
                    if ancestors.contains(required) {
                        continue;
                    }
                }
                return Err(Error::Incompatible {
                    expected: owner.into(),
                    actual: visit.owner.into(),
                });
            }
            if let Some(item) = item {
                pending.push(item);
                lists.insert(visit.owner, BTreeSet::from([(visit.owner, item)]));
            }
        }
        Ok(CheckedType {
            implementation,
            order,
            fields,
        })
    }

    pub fn field_declarations(&self, kind: &str) -> Result<BTreeMap<MemberId, &Field>, Error> {
        let ty = self.checked_type(kind, &mut Validation::default())?;
        Ok(Rc::unwrap_or_clone(ty).fields)
    }

    pub fn fields(&self, value: &Value) -> Result<Fields, Error> {
        self.implementation(value.kind())?.fields(value)
    }

    pub fn validate(&self, expected: &str, value: &Value) -> Result<(), Error> {
        self.validate_at(expected, value, MAX_VALUE_DEPTH, &mut Validation::default())
    }

    pub(crate) fn check_declaration<'a>(
        &'a self,
        key: &MemberId,
        property: &Property,
        checks: &mut Validation<'a>,
    ) -> Result<Option<&'a str>, Error> {
        let ty = self.checked_type(&property.kind, checks)?;
        if property.inheritance == Inheritance::Union && ty.implementation.item_type().is_none() {
            return Err(Error::Invalid("union requires a list".into()).at(key));
        }
        if let Some(default) = &property.default {
            self.check_property(key, property, default, checks)?;
        }
        let prototype = self.entity(&property.kind)?.property_base.as_deref();
        if let Some(base) = prototype
            && !checks.property_bases.contains(base)
        {
            self.order(base)?;
            checks.property_bases.insert(base);
        }
        Ok(prototype)
    }

    pub(crate) fn check_property<'a>(
        &'a self,
        key: &MemberId,
        property: &Property,
        value: &Value,
        checks: &mut Validation<'a>,
    ) -> Result<(), Error> {
        self.validate_at(&property.kind, value, MAX_VALUE_DEPTH, checks)
            .map_err(|e| e.at(key))?;
        if let Some(check) = property.check {
            check(value).map_err(|e| e.at(key))?;
        }
        Ok(())
    }

    fn validate_at<'a>(
        &'a self,
        expected: &str,
        value: &Value,
        remaining: usize,
        checks: &mut Validation<'a>,
    ) -> Result<(), Error> {
        let next = remaining
            .checked_sub(1)
            .ok_or(Error::NestingLimit(MAX_VALUE_DEPTH))?;
        let ty = self
            .assignable_type(expected, value.kind(), checks)?
            .ok_or_else(|| Error::Incompatible {
                expected: expected.into(),
                actual: value.kind().into(),
            })?;
        ty.implementation.validate(value)?;
        for parent in &ty.order {
            if parent.owner != value.kind()
                && let Some(ancestor) = self.types.get(parent.owner)
            {
                ancestor.validate_subtype(self, value)?;
            }
        }
        if let Some(item) = ty.implementation.item_type() {
            for v in value.native::<Vec<Value>>()? {
                self.validate_at(item, v, next, checks)?;
            }
        }
        let mut fields = ty.implementation.fields(value)?;
        for (key, field) in &ty.fields {
            self.check_field(key, field, fields.remove(key).as_ref(), next, checks)?;
        }
        if let Some(key) = fields.into_keys().next() {
            return Err(Error::Undeclared(key));
        }
        Ok(())
    }

    pub(crate) fn check_field_edit(
        &self,
        kind: &str,
        property: &MemberId,
        key: &MemberId,
        value: Option<&Value>,
    ) -> Result<(), Error> {
        let mut checks = Validation::default();
        let ty = self.checked_type(kind, &mut checks)?;
        let field = ty
            .fields
            .get(key)
            .ok_or_else(|| Error::Undeclared(key.clone()))?;
        self.check_field(key, field, value, MAX_VALUE_DEPTH - 1, &mut checks)
            .map_err(|e| e.at(property))
    }

    fn check_field<'a>(
        &'a self,
        key: &MemberId,
        field: &Field,
        value: Option<&Value>,
        remaining: usize,
        checks: &mut Validation<'a>,
    ) -> Result<(), Error> {
        if let Some(value) = value {
            self.validate_at(&field.kind, value, remaining, checks)
                .map_err(|e| e.at(key))?;
            if let Some(check) = field.check {
                check(value).map_err(|e| e.at(key))?;
            }
        } else if field.required {
            return Err(Error::Required(key.clone()));
        }
        Ok(())
    }
}
