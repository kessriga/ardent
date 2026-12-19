use std::any::Any;
use std::fmt;
use std::sync::Arc;

use crate::{Error, Fields, Model, Record};

/// A concrete type identity and an immutable Rust payload. The catalog checks inputs before assignment.
#[derive(Clone, Debug)]
pub struct Value {
    kind: String,
    data: Arc<dyn Any + Send + Sync>,
}

impl Value {
    pub fn new<T: Send + Sync + 'static>(kind: &str, data: T) -> Self {
        Self {
            kind: kind.into(),
            data: Arc::new(data),
        }
    }

    pub fn kind(&self) -> &str {
        &self.kind
    }

    /// Borrow the exact Rust representation. Use `Model::fields` for a nominal ancestor's fields.
    pub fn native<T: 'static>(&self) -> Result<&T, Error> {
        self.data
            .downcast_ref()
            .ok_or_else(|| Error::Representation(self.kind.clone()))
    }
}

/// Implement this for a native type or provider adapter. Parsing must recover a formatted value.
/// The catalog supplies nested types for composites. Return a fixed default or leave it absent.
pub trait ValueType: Any + Send + Sync {
    type Repr: Send + Sync + 'static;

    fn parse(&self, model: &Model, text: &str) -> Result<Self::Repr, Error>;
    fn format(&self, model: &Model, value: &Self::Repr) -> Result<String, Error>;
    fn equal(&self, model: &Model, a: &Self::Repr, b: &Self::Repr) -> Result<bool, Error>;

    /// Opt into indexed union if every valid value has a key and keys agree exactly with `equal`.
    fn equality_key(&self, _value: &Self::Repr) -> Option<String> {
        None
    }

    fn validate(&self, _value: &Self::Repr) -> Result<(), Error> {
        Ok(())
    }

    /// Check this type's constraints on a descendant. For a different native representation,
    /// override this method and read the shared fields through `model.fields(value)`.
    fn validate_subtype(&self, _model: &Model, value: &Value) -> Result<(), Error> {
        self.validate(value.native()?)
    }

    fn intrinsic_default(&self) -> Option<Self::Repr> {
        None
    }

    fn fields(&self, _value: &Self::Repr) -> Result<Fields, Error> {
        Ok(Fields::new())
    }

    /// Preserve the edited field's concrete type or return an error. The model checks the field
    /// before this call and validates the rebuilt value before assignment.
    fn replace_fields(&self, _fields: Fields) -> Result<Self::Repr, Error> {
        Err(Error::Invalid("fields are read-only".into()))
    }

    fn item_type(&self) -> Option<&str> {
        None
    }

    /// Opt into list indexing only when `equal` compares length and typed items in order.
    /// Lists with other equality rules use their own `equality_key` or direct comparison.
    fn uses_ordered_item_equality(&self) -> bool {
        false
    }
}

// Erase only at the registry boundary. Implementors never downcast an input.
pub(crate) struct Binding<T> {
    pub name: String,
    pub implementation: T,
}

impl dyn ValueType<Repr = Value> {
    pub(crate) fn is_record(&self) -> bool {
        (self as &dyn Any).is::<Binding<Record>>()
    }
}

impl<T: ValueType> ValueType for Binding<T> {
    type Repr = Value;

    fn parse(&self, model: &Model, text: &str) -> Result<Value, Error> {
        Ok(Value::new(
            &self.name,
            self.implementation.parse(model, text)?,
        ))
    }

    fn format(&self, model: &Model, value: &Value) -> Result<String, Error> {
        self.implementation.format(model, value.native()?)
    }

    fn equal(&self, model: &Model, a: &Value, b: &Value) -> Result<bool, Error> {
        self.implementation.equal(model, a.native()?, b.native()?)
    }

    fn equality_key(&self, value: &Value) -> Option<String> {
        self.implementation.equality_key(value.native().ok()?)
    }

    fn validate(&self, value: &Value) -> Result<(), Error> {
        self.implementation.validate(value.native()?)
    }

    fn validate_subtype(&self, model: &Model, value: &Value) -> Result<(), Error> {
        self.implementation.validate_subtype(model, value)
    }

    fn intrinsic_default(&self) -> Option<Value> {
        self.implementation
            .intrinsic_default()
            .map(|v| Value::new(&self.name, v))
    }

    fn fields(&self, value: &Value) -> Result<Fields, Error> {
        self.implementation.fields(value.native()?)
    }

    fn replace_fields(&self, fields: Fields) -> Result<Value, Error> {
        Ok(Value::new(
            &self.name,
            self.implementation.replace_fields(fields)?,
        ))
    }

    fn item_type(&self) -> Option<&str> {
        self.implementation.item_type()
    }

    fn uses_ordered_item_equality(&self) -> bool {
        self.implementation.uses_ordered_item_equality()
    }
}

pub(crate) struct Scalar<T>(pub T, pub fn(&T) -> bool);

impl<T> ValueType for Scalar<T>
where
    T: std::str::FromStr + fmt::Display + Clone + PartialEq + Send + Sync + 'static,
    T::Err: fmt::Display,
{
    type Repr = T;

    fn validate(&self, value: &T) -> Result<(), Error> {
        if !(self.1)(value) {
            return Err(Error::Invalid(value.to_string()));
        }
        Ok(())
    }

    fn parse(&self, _: &Model, text: &str) -> Result<T, Error> {
        text.parse()
            .map_err(|e: T::Err| Error::Invalid(e.to_string()))
    }

    fn format(&self, _: &Model, value: &T) -> Result<String, Error> {
        Ok(value.to_string())
    }

    fn equal(&self, _: &Model, a: &T, b: &T) -> Result<bool, Error> {
        Ok(a == b)
    }

    fn equality_key(&self, value: &T) -> Option<String> {
        // Both signs of floating-point zero must use the same key.
        Some(if value == &self.0 { &self.0 } else { value }.to_string())
    }

    fn intrinsic_default(&self) -> Option<T> {
        Some(self.0.clone())
    }
}
