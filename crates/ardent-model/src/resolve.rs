use std::collections::{BTreeMap, HashMap, HashSet};
use std::mem;
use std::rc::Rc;

use crate::catalog::Validation;
use crate::{
    Action, Child, Choice, Contribution, Entity, Error, Fields, Inheritance, MemberId, Model,
    Property, Rule, Value, Visit,
};

#[derive(Eq, Hash, PartialEq)]
enum UnionKey<'a> {
    Native(&'a str, String),
    List(&'a str, Vec<UnionKey<'a>>),
    Record(&'a str, Vec<(&'a MemberId, UnionKey<'a>)>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Calculation {
    Formula,
    Provider,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source<'a> {
    Entity(&'a str),
    ChildDefault(&'a str),
    Calculated(Calculation),
}

#[derive(Default)]
pub struct ResolvedInstance<'a> {
    pub properties: BTreeMap<MemberId, ResolvedProperty<'a>>,
    pub children: BTreeMap<&'a str, Child<'a>>,
    pub actions: BTreeMap<&'a Action, Choice<'a>>,
    pub requirements: BTreeMap<&'a MemberId, Vec<Visit<'a>>>,
    pub rules: Vec<(Visit<'a>, &'a Rule)>,
}

pub struct ResolvedProperty<'a> {
    pub declaration: &'a Property,
    pub route: Visit<'a>,
    pub prototype: Option<&'a str>,
    pub local: Option<&'a Contribution>,
    pub replacement: Option<&'a Value>,
    pub effective: Result<Option<Value>, Error>,
    pub sources: Vec<Source<'a>>,
    model: &'a Model,
    inputs: Vec<(Source<'a>, Option<&'a Value>)>,
}

impl<'a> ResolvedInstance<'a> {
    pub fn value(&self, key: &MemberId) -> Result<Option<&Value>, Error> {
        Ok(self
            .property(key)?
            .effective
            .as_ref()
            .map_err(Clone::clone)?
            .as_ref())
    }

    pub fn property(&self, key: &MemberId) -> Result<&ResolvedProperty<'a>, Error> {
        self.properties
            .get(key)
            .ok_or_else(|| Error::Undeclared(key.clone()))
    }

    /// Attach an evaluation to this snapshot. Failed and absent results never fall back to an input.
    pub fn supply(
        &mut self,
        key: &MemberId,
        origin: Calculation,
        result: Result<Option<Value>, Error>,
    ) -> Result<(), Error> {
        let property = self
            .properties
            .get_mut(key)
            .ok_or_else(|| Error::Undeclared(key.clone()))?;
        property.effective =
            result.and_then(|out| property.checked(key, out, &mut Validation::default()));
        property.sources = vec![Source::Calculated(origin)];
        Ok(())
    }

    fn collect(
        &mut self,
        model: &'a Model,
        receiver: &'a Entity,
        visit: Visit<'a>,
        checks: &mut Validation<'a>,
    ) -> Result<(), Error> {
        let entity = model.entity(visit.owner)?;
        for (name, declaration) in &entity.properties {
            let key = MemberId::new(visit.owner, name);
            let prototype = model.check_declaration(&key, declaration, checks)?;
            let property = ResolvedProperty {
                declaration,
                route: visit,
                prototype,
                local: receiver.values.get(&key),
                replacement: None,
                effective: Ok(None),
                sources: Vec::new(),
                model,
                inputs: Vec::new(),
            };
            self.properties.insert(key, property);
        }
        for (name, defaults) in &entity.children {
            self.children
                .entry(name)
                .or_default()
                .contribute(visit, defaults);
        }
        for grant in &entity.grants {
            self.actions
                .entry(grant)
                .or_default()
                .grant(visit, receiver.enabled.get(grant).copied());
        }
        for key in &entity.requirements {
            visit.record(self.requirements.entry(key).or_default());
        }
        self.rules
            .extend(entity.rules.iter().map(|rule| (visit, rule)));
        Ok(())
    }

    fn contribute(
        &mut self,
        owner: &'a str,
        entity: &'a Entity,
        checks: &mut Validation<'a>,
    ) -> Result<(), Error> {
        for (key, input) in &entity.values {
            let property = self
                .properties
                .get_mut(key)
                .ok_or_else(|| Error::Undeclared(key.clone()))?;
            let value = match input {
                Contribution::Set(value) => {
                    property
                        .model
                        .check_property(key, property.declaration, value, checks)?;
                    Some(value)
                }
                Contribution::Clear => None,
            };
            property.inputs.push((Source::Entity(owner), value));
        }
        Ok(())
    }
}

impl Model {
    fn union_key<'a>(&self, value: &'a Value) -> Result<Option<UnionKey<'a>>, Error> {
        let kind = value.kind();
        let ty = self.implementation(kind)?;
        if ty.uses_ordered_item_equality() && ty.item_type().is_some() {
            let items = value.native::<Vec<Value>>()?;
            let mut keys = Vec::with_capacity(items.len());
            for item in items {
                let Some(key) = self.union_key(item)? else {
                    return Ok(None);
                };
                keys.push(key);
            }
            return Ok(Some(UnionKey::List(kind, keys)));
        }
        if !ty.is_record() {
            return Ok(ty
                .equality_key(value)
                .map(|key| UnionKey::Native(kind, key)));
        }
        let fields = value.native::<Fields>()?;
        let mut keys = Vec::with_capacity(fields.len());
        for (id, field) in fields {
            let Some(key) = self.union_key(field)? else {
                return Ok(None);
            };
            keys.push((id, key));
        }
        Ok(Some(UnionKey::Record(kind, keys)))
    }

    pub fn resolve<'a>(&'a self, receiver: &'a str) -> Result<ResolvedInstance<'a>, Error> {
        self.resolve_with(receiver, None)
    }

    /// The caller decides which actual child matches a named declaration.
    pub fn resolve_child<'a>(
        &'a self,
        receiver: &'a str,
        child: &Child<'a>,
    ) -> Result<ResolvedInstance<'a>, Error> {
        self.resolve_with(receiver, Some(child))
    }

    fn check_contributors(&self, order: &[Visit<'_>]) -> Result<(), Error> {
        let mut requested = HashSet::new();
        let mut last_child = HashMap::new();
        for visit in order {
            let entity = self.entity(visit.owner)?;
            for key in entity.values.keys().chain(&entity.requirements) {
                requested.insert(key.owner.as_str());
            }
            for parent in entity.parents() {
                last_child.insert(parent, visit.owner);
            }
        }
        if requested.is_empty() {
            return Ok(());
        }

        // Siblings share unchanged scopes. The last child can extend a unique set in place.
        let mut scopes = HashMap::<_, Rc<HashSet<&str>>>::new();
        for visit in order {
            let entity = self.entity(visit.owner)?;
            let mut parents = entity.parents().filter_map(|parent| {
                if last_child.get(parent) == Some(&visit.owner) {
                    scopes.remove(parent)
                } else {
                    scopes.get(parent).cloned()
                }
            });
            let mut scope = parents.next().unwrap_or_default();
            for mut inherited in parents {
                if Rc::ptr_eq(&scope, &inherited) {
                    continue;
                }
                if inherited.len() > scope.len() {
                    mem::swap(&mut scope, &mut inherited);
                }
                Rc::make_mut(&mut scope).extend(inherited.iter().copied());
            }
            if requested.contains(visit.owner) && !entity.properties.is_empty() {
                Rc::make_mut(&mut scope).insert(visit.owner);
            }
            for key in entity.values.keys().chain(&entity.requirements) {
                if !scope.contains(key.owner.as_str()) {
                    return Err(Error::Undeclared(key.clone()));
                }
            }
            if !scope.is_empty() && last_child.contains_key(visit.owner) {
                scopes.insert(visit.owner, scope);
            }
        }
        Ok(())
    }

    fn resolve_with<'a>(
        &'a self,
        receiver: &'a str,
        child: Option<&Child<'a>>,
    ) -> Result<ResolvedInstance<'a>, Error> {
        let order = self.order(receiver)?;
        // The receiver can use every declaration collected below.
        if let Some((_, prototypes)) = order.split_last() {
            self.check_contributors(prototypes)?;
        }
        let entity = self.entity(receiver)?;
        let mut result = ResolvedInstance::default();
        let mut checks = Validation::default();
        for &visit in &order {
            result.collect(self, entity, visit, &mut checks)?;
        }
        for key in result.requirements.keys() {
            result.property(key)?;
        }
        for visit in order.into_iter().filter(|v| v.owner != receiver) {
            result.contribute(visit.owner, self.entity(visit.owner)?, &mut checks)?;
        }
        if let Some(child) = child {
            for (&key, &(owner, value)) in &child.defaults {
                if let Some(property) = result.properties.get_mut(key) {
                    self.check_property(key, property.declaration, value, &mut checks)?;
                    property
                        .inputs
                        .push((Source::ChildDefault(owner), Some(value)));
                }
            }
        }
        result.contribute(receiver, entity, &mut checks)?;
        for (key, property) in &mut result.properties {
            property.finish(receiver, key, &mut checks);
        }
        Ok(result)
    }
}

impl<'a> ResolvedProperty<'a> {
    fn checked(
        &self,
        key: &MemberId,
        out: Option<Value>,
        checks: &mut Validation<'a>,
    ) -> Result<Option<Value>, Error> {
        if let Some(value) = &out {
            self.model
                .check_property(key, self.declaration, value, checks)?;
        }
        Ok(out)
    }

    fn present(&self) -> impl Iterator<Item = (Source<'a>, &'a Value)> + '_ {
        self.inputs
            .iter()
            .filter_map(|&(source, value)| Some((source, value?)))
    }

    fn finish(&mut self, receiver: &str, key: &MemberId, checks: &mut Validation<'a>) {
        let replacement = self.inputs.last().copied();
        self.replacement = replacement.and_then(|(_, value)| value);
        if self.declaration.inheritance == Inheritance::Union {
            self.effective = self.union().and_then(|out| self.checked(key, out, checks));
            self.sources = self.present().map(|(source, _)| source).collect();
        } else if let Some((source, value)) = replacement
            && (self.declaration.inheritance == Inheritance::Replace
                || source == Source::Entity(receiver)
                || matches!(source, Source::ChildDefault(_)))
        {
            self.effective = Ok(value.cloned());
            self.sources.push(source);
        }
    }

    /// Obtain the union input independently of the property's selected formula.
    pub fn union(&self) -> Result<Option<Value>, Error> {
        let kind = &self.declaration.kind;
        if self.model.implementation(kind)?.item_type().is_none() {
            return Err(Error::Invalid("union requires a list".into()));
        }
        let lists = self
            .present()
            .map(|(_, list)| list.native::<Vec<Value>>())
            .collect::<Result<Vec<_>, _>>()?;
        let mut keys = HashSet::new();
        let values = crate::union(lists, |known, &item| {
            if let Some(key) = self.model.union_key(item)? {
                return Ok(keys.insert(key));
            }
            for &other in known {
                if self.model.equal_validated(other, item)? {
                    return Ok::<_, Error>(false);
                }
            }
            Ok(true)
        })?;
        Ok(values.map(|values| Value::new(kind, values.into_iter().cloned().collect::<Vec<_>>())))
    }
}
