//! Settings carried by a property type and applied to every value of that type.

mod wire;
pub(super) use wire::mapping;

use serde::{Deserialize, Serialize};

use super::ValueType;
use crate::view::FieldValue;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TypeSetting {
    pub name: &'static str,
    pub value_type: ValueType,
}

/// Implement this on a value type's settings to expose editable fields in the property viewer.
/// Return the stored spelling for each populated field and validate edits before returning the new
/// settings. An empty draft clears an optional field.
pub trait CompositeTypeSettings: Sized {
    fn setting_fields() -> &'static [TypeSetting];
    fn setting_value(&self, setting: TypeSetting) -> Option<String>;
    fn with_setting(self, setting: TypeSetting, draft: &str) -> Result<Self, String>;
}

const MIN: TypeSetting = TypeSetting {
    name: "min",
    value_type: ValueType::Integer,
};
const MAX: TypeSetting = TypeSetting {
    name: "max",
    value_type: ValueType::Integer,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(untagged)]
enum Integer {
    Signed(i64),
    Unsigned(u64),
}

impl Integer {
    fn from_value(value: &FieldValue) -> Option<Self> {
        match *value {
            FieldValue::Integer(v) => Some(Self::Signed(v)),
            FieldValue::Unsigned(v) => Some(Self::Unsigned(v)),
            _ => None,
        }
    }

    fn exact(self) -> i128 {
        match self {
            Self::Signed(v) => i128::from(v),
            Self::Unsigned(v) => i128::from(v),
        }
    }
}

/// Inclusive limits in the signed and unsigned 64-bit integer domain used by stored properties.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize)]
pub struct IntegerBounds {
    #[serde(skip_serializing_if = "Option::is_none")]
    min: Option<Integer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max: Option<Integer>,
}

impl IntegerBounds {
    pub(super) fn contains(self, value: &FieldValue) -> bool {
        let Some(value) = Integer::from_value(value).map(Integer::exact) else {
            return false;
        };
        self.min.is_none_or(|min| min.exact() <= value)
            && self.max.is_none_or(|max| value <= max.exact())
    }

    fn validate(self) -> Result<Self, String> {
        if let (Some(min), Some(max)) = (self.min, self.max)
            && min.exact() > max.exact()
        {
            return Err("Integer min must be less than or equal to max.".into());
        }
        Ok(self)
    }
}

impl CompositeTypeSettings for IntegerBounds {
    fn setting_fields() -> &'static [TypeSetting] {
        &[MIN, MAX]
    }

    fn setting_value(&self, setting: TypeSetting) -> Option<String> {
        let endpoint = match setting {
            MIN => self.min,
            MAX => self.max,
            _ => None,
        }?;
        Some(endpoint.exact().to_string())
    }

    fn with_setting(mut self, setting: TypeSetting, draft: &str) -> Result<Self, String> {
        let endpoint = match setting {
            MIN => &mut self.min,
            MAX => &mut self.max,
            _ => return Err(format!("Unknown Integer setting {:?}.", setting.name)),
        };
        *endpoint = if draft.is_empty() {
            None
        } else {
            Some(
                ValueType::Integer
                    .parse(draft)
                    .as_ref()
                    .and_then(Integer::from_value)
                    .ok_or_else(|| format!("{} must be an Integer.", setting.name))?,
            )
        };
        self.validate()
    }
}

impl ValueType {
    pub fn unconfigured(self) -> Self {
        match self {
            Self::BoundedInteger(_) => Self::Integer,
            Self::BoundedIntegerList(_) => Self::IntegerList,
            other => other,
        }
    }

    pub fn setting_fields(self) -> &'static [TypeSetting] {
        match self.choice_kind().unconfigured() {
            Self::Integer => IntegerBounds::setting_fields(),
            _ => &[],
        }
    }

    fn bounds(self) -> Option<IntegerBounds> {
        match self.choice_kind() {
            Self::Integer => Some(IntegerBounds::default()),
            Self::BoundedInteger(bounds) => Some(bounds),
            _ => None,
        }
    }

    pub fn setting_value(self, setting: TypeSetting) -> Option<String> {
        self.bounds()?.setting_value(setting)
    }

    pub fn with_setting(self, setting: TypeSetting, draft: &str) -> Result<Self, String> {
        let settings = self
            .bounds()
            .ok_or_else(|| format!("{} has no {} setting.", self.type_name(), setting.name))?;
        let bounds = settings.with_setting(setting, draft)?;
        Ok(if bounds == IntegerBounds::default() {
            self.unconfigured()
        } else if self.item_type().is_some() {
            Self::BoundedIntegerList(bounds)
        } else {
            Self::BoundedInteger(bounds)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_settings_share_inclusive_exact_bounds_with_list_items() -> Result<(), String> {
        let top = u64::MAX.to_string();
        let lower = (u64::MAX - 1).to_string();
        let excluded = (u64::MAX - 2).to_string();
        let scalar = ValueType::Integer
            .with_setting(MIN, &lower)?
            .with_setting(MAX, &top)?;
        let list = ValueType::IntegerList
            .with_setting(MAX, &top)?
            .with_setting(MIN, &lower)?;
        assert_eq!(list.item_type(), Some(scalar));
        for kind in [scalar, list] {
            assert_eq!(kind.setting_fields(), &[MIN, MAX]);
            assert_eq!(kind.setting_value(MIN), Some(lower.clone()));
            assert_eq!(kind.setting_value(MAX), Some(top.clone()));
        }
        assert_eq!(
            scalar.parse(&lower),
            Some(FieldValue::Unsigned(u64::MAX - 1))
        );
        assert_eq!(scalar.parse(&top), Some(FieldValue::Unsigned(u64::MAX)));
        assert_eq!(scalar.parse(&excluded), None);
        let excluded = FieldValue::Unsigned(u64::MAX - 2);
        assert!(scalar.display(&excluded).is_none());
        assert!(list.collect_list([excluded.clone()]).is_none());
        assert!(
            list.list_display(&FieldValue::Values(vec![excluded]))
                .is_none()
        );
        assert!(list.parse(&format!("[{lower},{top}]")).is_some());
        assert!(list.parse("[0]").is_none());
        assert!(list.parse("[]").is_some());
        assert!(
            scalar
                .parse_allowed(&top, Some(&[FieldValue::Unsigned(u64::MAX - 1)]))
                .is_none()
        );
        assert!(
            list.parse_allowed("[0]", Some(&[FieldValue::Integer(0)]))
                .is_none()
        );
        Ok(())
    }

    #[test]
    fn clearing_and_replacing_endpoints_preserves_the_other_setting() -> Result<(), String> {
        let low = i64::MIN.to_string();
        let scalar = ValueType::Integer
            .with_setting(MIN, &low)?
            .with_setting(MAX, "-1")?;
        assert_eq!(scalar.parse(&low), Some(FieldValue::Integer(i64::MIN)));
        assert!(scalar.parse("-1").is_some());
        assert!(scalar.parse("0").is_none());
        assert!(scalar.with_setting(MIN, "0").is_err());
        assert!(scalar.with_setting(MAX, "-9223372036854775809").is_err());
        assert!(scalar.with_setting(MAX, "18446744073709551616").is_err());
        assert!(scalar.with_setting(MIN, "2.0").is_err());
        assert!(scalar.with_setting(MAX, &low)?.parse(&low).is_some());
        let open = scalar.with_setting(MIN, "")?;
        assert_eq!(open.setting_value(MIN), None);
        assert_eq!(open.setting_value(MAX).as_deref(), Some("-1"));
        assert_eq!(open.with_setting(MAX, "")?, ValueType::Integer);
        assert_eq!(
            ValueType::IntegerList
                .with_setting(MIN, "0")?
                .with_setting(MIN, "")?,
            ValueType::IntegerList
        );
        assert!(ValueType::NumberList.setting_fields().is_empty());
        assert!(ValueType::String.with_setting(MAX, "2").is_err());
        Ok(())
    }
}
