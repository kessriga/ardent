use crate::encoding;
use crate::{Error, Fields, Model, Value, ValueType};

/// A composite whose field declarations are supplied as data on its type entity.
pub struct Record;

impl ValueType for Record {
    type Repr = Fields;

    fn validate_subtype(&self, _: &Model, _: &Value) -> Result<(), Error> {
        // The catalog checks record constraints on the descendant's declared fields.
        Ok(())
    }

    fn parse(&self, model: &Model, text: &str) -> Result<Fields, Error> {
        encoding::read_fields(model, serde_json::from_str(text)?)
    }

    fn format(&self, model: &Model, fields: &Fields) -> Result<String, Error> {
        Ok(serde_json::to_string(&encoding::write_fields(
            model, fields,
        )?)?)
    }

    fn equal(&self, model: &Model, a: &Fields, b: &Fields) -> Result<bool, Error> {
        if a.keys().ne(b.keys()) {
            return Ok(false);
        }
        equal_items(model, a.values().zip(b.values()))
    }

    fn fields(&self, value: &Fields) -> Result<Fields, Error> {
        Ok(value.clone())
    }

    fn replace_fields(&self, fields: Fields) -> Result<Fields, Error> {
        Ok(fields)
    }
}

/// Register a separate named type for each list element type.
pub struct List {
    pub item: String,
}

impl ValueType for List {
    type Repr = Vec<Value>;

    fn item_type(&self) -> Option<&str> {
        Some(&self.item)
    }

    fn uses_ordered_item_equality(&self) -> bool {
        true
    }

    fn parse(&self, model: &Model, text: &str) -> Result<Vec<Value>, Error> {
        encoding::read_list(model, serde_json::from_str(text)?)
    }

    fn format(&self, model: &Model, values: &Vec<Value>) -> Result<String, Error> {
        Ok(serde_json::to_string(&encoding::write_list(
            model, values,
        )?)?)
    }

    fn equal(&self, model: &Model, a: &Vec<Value>, b: &Vec<Value>) -> Result<bool, Error> {
        Ok(a.len() == b.len() && equal_items(model, a.iter().zip(b))?)
    }

    fn intrinsic_default(&self) -> Option<Vec<Value>> {
        Some(Vec::new())
    }
}

fn equal_items<'a>(
    model: &Model,
    pairs: impl Iterator<Item = (&'a Value, &'a Value)>,
) -> Result<bool, Error> {
    for (a, b) in pairs {
        if !model.equal_validated(a, b)? {
            return Ok(false);
        }
    }
    Ok(true)
}
