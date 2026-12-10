use std::{fmt, str::FromStr};

use super::{TypeSetting, ValueType};
use crate::yaml;

/// A half-open integer interval. Equal endpoints denote an empty interval.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RangeValue {
    pub start: i64,
    pub end: i64,
}

impl FromStr for RangeValue {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let range = yaml::range::parse(text)
            .ok_or("Expected start..end with integer endpoints and start <= end.")?;
        Ok(Self {
            start: range.start,
            end: range.end,
        })
    }
}

impl fmt::Display for RangeValue {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}..{}", self.start, self.end)
    }
}

impl ValueType {
    /// Ordered fields of an instance of this value type.
    pub fn value_fields(self) -> &'static [TypeSetting] {
        match self {
            Self::Range => &[
                TypeSetting {
                    name: "start",
                    value_type: Self::Integer,
                },
                TypeSetting {
                    name: "end",
                    value_type: Self::Integer,
                },
            ],
            _ => &[],
        }
    }

    /// Read the fields from the complete wire value for editing.
    pub fn field_values(self, wire: &str) -> Option<Vec<String>> {
        match self {
            Self::Range => {
                let range: RangeValue = wire.parse().ok()?;
                Some(vec![range.start.to_string(), range.end.to_string()])
            }
            _ => None,
        }
    }

    /// Validate the complete set of field drafts and encode them for the property writer.
    pub fn compose_fields(self, fields: &[String]) -> Result<String, String> {
        match (self, fields) {
            (Self::Range, [start, end]) => format!("{start}..{end}")
                .parse::<RangeValue>()
                .map(|range| range.to_string())
                .map_err(str::to_owned),
            _ => Err(format!("Unexpected fields for {self}.")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tags::PropertyDefinition;
    use crate::view::FieldValue;

    #[test]
    fn declared_ranges_round_trip_as_yaml_scalars_and_edit_as_fields()
    -> Result<(), Box<dyn std::error::Error>> {
        let declared: ValueType = serde_saphyr::from_str("range")?;
        assert_eq!(declared, ValueType::Range);
        assert!(ValueType::TYPE_NAMES.contains(&declared.type_name()));
        for (start, end) in [(12, 27), (0, 0), (i64::MIN, i64::MAX)] {
            let fields = [start.to_string(), end.to_string()];
            let wire = declared.compose_fields(&fields)?;
            let value = PropertyDefinition::new(declared, false)
                .parse(&wire)
                .ok_or("rejected range")?;
            let yaml = yaml::to_string(&value)?;
            let reopened: FieldValue = serde_saphyr::from_str(&yaml)?;
            assert_eq!(reopened, value);
            assert_eq!(declared.display(&reopened).as_deref(), Some(wire.as_str()));
            assert_eq!(
                declared.field_values(&wire).as_deref(),
                Some(fields.as_slice())
            );
            assert_eq!(ValueType::String.parse(&wire), Some(reopened));
            assert!(ValueType::String.field_values(&wire).is_none());
            if start == 12 {
                assert_eq!(yaml.trim(), "12..27");
            }
        }
        for invalid in [
            "",
            "12",
            "27..12",
            "0..",
            "0..1..2",
            "0..9223372036854775808",
        ] {
            assert!(declared.parse(invalid).is_none(), "{invalid}");
            let text = FieldValue::Text(invalid.into());
            assert!(declared.display(&text).is_none());
            assert_eq!(ValueType::String.display(&text).as_deref(), Some(invalid));
        }
        assert!(declared.compose_fields(&["4".into(), "2".into()]).is_err());
        Ok(())
    }
}
