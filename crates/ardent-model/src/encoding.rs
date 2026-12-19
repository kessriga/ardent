//! In-memory interchange between callers with the same declarations.

use serde::{Deserialize, Serialize};

use crate::catalog::Validation;
use crate::{Error, Fields, MemberId, Model, Value};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    member: MemberId,
    declared: String,
    value: Encoded,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Encoded {
    kind: String,
    payload: Payload,
}

#[derive(Serialize, Deserialize)]
enum Payload {
    Text(String),
    Fields(Vec<(MemberId, Encoded)>),
    Items(Vec<Encoded>),
}

impl Model {
    /// Encode a property against its declaration. Names survive across independent catalogs.
    pub fn encode(&self, key: &MemberId, value: &Value) -> Result<Vec<u8>, Error> {
        let mut checks = Validation::default();
        let property = self.declaration(&key.owner, key, &mut checks)?;
        self.check_property(key, property, value, &mut checks)?;
        Ok(serde_json::to_vec(&Stored {
            member: key.clone(),
            declared: property.kind.clone(),
            value: Encoded::write(self, value)?,
        })?)
    }

    /// Register the owner and all concrete and inherited types before decoding.
    pub fn decode(&self, bytes: &[u8]) -> Result<(MemberId, Value), Error> {
        let stored: Stored = serde_json::from_slice(bytes)?;
        let mut checks = Validation::default();
        let property = self.declaration(&stored.member.owner, &stored.member, &mut checks)?;
        if stored.declared != property.kind {
            return Err(Error::Incompatible {
                expected: property.kind.clone(),
                actual: stored.declared,
            });
        }
        let value = stored.value.read(self)?;
        self.check_property(&stored.member, property, &value, &mut checks)?;
        Ok((stored.member, value))
    }
}

impl Encoded {
    fn write(model: &Model, value: &Value) -> Result<Self, Error> {
        let kind = value.kind().to_owned();
        let implementation = model.implementation(&kind)?;
        let payload = if implementation.is_record() {
            Payload::Fields(write_fields(model, value.native()?)?)
        } else if implementation.item_type().is_some() {
            Payload::Items(write_list(model, value.native::<Vec<Value>>()?)?)
        } else {
            Payload::Text(implementation.format(model, value)?)
        };
        Ok(Self { kind, payload })
    }

    fn read(self, model: &Model) -> Result<Value, Error> {
        let implementation = model.implementation(&self.kind)?;
        match self.payload {
            Payload::Fields(fields) if implementation.is_record() => {
                Ok(Value::new(&self.kind, read_fields(model, fields)?))
            }
            Payload::Items(items) if implementation.item_type().is_some() => {
                Ok(Value::new(&self.kind, read_list(model, items)?))
            }
            Payload::Text(text)
                if !implementation.is_record() && implementation.item_type().is_none() =>
            {
                implementation.parse(model, &text)
            }
            _ => Err(Error::Representation(self.kind)),
        }
    }
}

pub(crate) fn write_fields(
    model: &Model,
    fields: &Fields,
) -> Result<Vec<(MemberId, Encoded)>, Error> {
    fields
        .iter()
        .map(|(key, value)| Ok((key.clone(), Encoded::write(model, value)?)))
        .collect()
}

pub(crate) fn read_fields(
    model: &Model,
    values: Vec<(MemberId, Encoded)>,
) -> Result<Fields, Error> {
    let mut fields = Fields::new();
    for (key, value) in values {
        if fields.insert(key.clone(), value.read(model)?).is_some() {
            return Err(Error::Invalid(format!("duplicate field {key}")));
        }
    }
    Ok(fields)
}

pub(crate) fn write_list(model: &Model, items: &[Value]) -> Result<Vec<Encoded>, Error> {
    items.iter().map(|v| Encoded::write(model, v)).collect()
}

pub(crate) fn read_list(model: &Model, items: Vec<Encoded>) -> Result<Vec<Value>, Error> {
    items.into_iter().map(|v| v.read(model)).collect()
}
