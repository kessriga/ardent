use crate::catalog::Validation;
use crate::{Contribution, Error, MemberId, Model, Property, ResolvedInstance, Value};

impl Model {
    pub(crate) fn declaration<'a>(
        &'a self,
        receiver: &str,
        key: &MemberId,
        checks: &mut Validation<'a>,
    ) -> Result<&'a Property, Error> {
        if !self
            .order(receiver)?
            .iter()
            .any(|visit| visit.owner == key.owner)
        {
            return Err(Error::Undeclared(key.clone()));
        }
        let property = self
            .entity(&key.owner)?
            .properties
            .get(&key.name)
            .ok_or_else(|| Error::Undeclared(key.clone()))?;
        self.check_declaration(key, property, checks)?;
        Ok(property)
    }

    /// Request a default without changing the property or its effective value.
    pub fn default_for(&self, key: &MemberId) -> Result<Option<Value>, Error> {
        let mut checks = Validation::default();
        let property = self.declaration(&key.owner, key, &mut checks)?;
        let implementation = self.implementation(&property.kind)?;
        let default = crate::default_value(implementation, property.default.clone());
        if property.default.is_none()
            && let Some(value) = &default
        {
            self.check_property(key, property, value, &mut checks)?;
        }
        Ok(default)
    }

    pub fn assign(&mut self, receiver: &str, key: &MemberId, value: Value) -> Result<(), Error> {
        self.update(receiver, key, Some(Contribution::Set(value)))
    }

    pub fn clear(&mut self, receiver: &str, key: &MemberId) -> Result<(), Error> {
        self.update(receiver, key, Some(Contribution::Clear))
    }

    pub fn restore(&mut self, receiver: &str, key: &MemberId) -> Result<(), Error> {
        self.update(receiver, key, None)
    }

    fn update(
        &mut self,
        receiver: &str,
        key: &MemberId,
        input: Option<Contribution>,
    ) -> Result<(), Error> {
        let mut checks = Validation::default();
        let property = self.declaration(receiver, key, &mut checks)?;
        if let Some(Contribution::Set(value)) = &input {
            self.check_property(key, property, value, &mut checks)?;
        }
        let entity = self
            .entities
            .get_mut(receiver)
            .ok_or_else(|| Error::Unknown(receiver.into()))?;
        if let Some(value) = input {
            entity.values.insert(key.clone(), value);
        } else {
            entity.values.remove(key);
        }
        Ok(())
    }

    /// Edit an ordinary receiver. Use `edit_child_field` when a parent supplies scoped defaults.
    pub fn edit_field(
        &mut self,
        receiver: &str,
        key: &MemberId,
        field: &MemberId,
        change: Option<Value>,
    ) -> Result<(), Error> {
        let updated = self.with_field(&self.resolve(receiver)?, key, field, change)?;
        self.assign(receiver, key, updated)
    }

    /// Copy the composite resolved for the caller's matching child, including the parent's defaults.
    pub fn edit_child_field(
        &mut self,
        parent: &str,
        name: &str,
        receiver: &str,
        key: &MemberId,
        field: &MemberId,
        change: Option<Value>,
    ) -> Result<(), Error> {
        let parent = self.resolve(parent)?;
        let defaults = parent
            .children
            .get(name)
            .ok_or_else(|| Error::Unknown(name.into()))?;
        let child = self.resolve_child(receiver, defaults)?;
        let updated = self.with_field(&child, key, field, change)?;
        self.assign(receiver, key, updated)
    }

    fn with_field(
        &self,
        instance: &ResolvedInstance<'_>,
        key: &MemberId,
        field: &MemberId,
        change: Option<Value>,
    ) -> Result<Value, Error> {
        let current = instance
            .value(key)?
            .ok_or_else(|| Error::Invalid(format!("{key} has no value")))?;
        self.check_field_edit(current.kind(), key, field, change.as_ref())?;
        let implementation = self.implementation(current.kind())?;
        let mut fields = implementation.fields(current)?;
        if let Some(value) = &change {
            fields.insert(field.clone(), value.clone());
        } else {
            fields.remove(field);
        }
        let updated = implementation.replace_fields(fields)?;
        if !implementation.is_record()
            && implementation.fields(&updated)?.get(field).map(Value::kind)
                != change.as_ref().map(Value::kind)
        {
            return Err(Error::Invalid(
                "native edit changed the field's concrete type or presence".into(),
            )
            .at(field)
            .at(key));
        }
        Ok(updated)
    }
}
