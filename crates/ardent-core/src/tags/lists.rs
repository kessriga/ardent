//! Typed list values retain item order and use a JSON array at string-based edit boundaries.

use super::ValueType;
use crate::view::FieldValue;

impl ValueType {
    pub fn item_type(self) -> Option<Self> {
        match self {
            Self::PropertyList => Some(Self::Property),
            Self::CommandList => Some(Self::Command),
            Self::ActionList => Some(Self::Action),
            Self::RuleList => Some(Self::Rule),
            Self::ArgumentList => Some(Self::Argument),
            Self::NodeList => Some(Self::Node),
            Self::ValueList => Some(Self::Value),
            Self::StringList => Some(Self::String),
            Self::BooleanList => Some(Self::Boolean),
            Self::IntegerList => Some(Self::Integer),
            Self::BoundedIntegerList(bounds) => Some(Self::BoundedInteger(bounds)),
            Self::NumberList => Some(Self::Number),
            Self::TagList => Some(Self::Tag),
            Self::ReferenceList => Some(Self::Reference),
            _ => None,
        }
    }

    /// The type of each allowed value supplied by this declaration.
    pub fn choice_kind(self) -> Self {
        self.item_type().unwrap_or(self)
    }

    pub fn type_name(&self) -> &str {
        match self {
            Self::String => "String",
            Self::Boolean => "Boolean",
            Self::Integer | Self::BoundedInteger(_) => "Integer",
            Self::Number => "Number",
            Self::Range => "Range",
            Self::Plugin(name) => name.as_str(),
            Self::TypeReference => "Type",
            Self::Command => "Command",
            Self::PropertyList => "List<Property>",
            Self::CommandList => "List<Command>",
            Self::Formula => "Formula",
            Self::Operation => "Operation",
            Self::Action => "Action",
            Self::Rule => "Rule",
            Self::RuleList => "List<Rule>",
            Self::Argument => "Argument",
            Self::Node => "Node",
            Self::Value => "Value",
            Self::Color => "Color",
            Self::Dyn => "Dyn",
            Self::ActionList => "List<Action>",
            Self::ArgumentList => "List<Argument>",
            Self::NodeList => "List<Node>",
            Self::ValueList => "List<Value>",
            Self::Tag => "Tag",
            Self::Reference => "Reference",
            Self::Property => "Property",
            Self::NodePath => "NodePath",
            Self::StringList => "List<String>",
            Self::BooleanList => "List<Boolean>",
            Self::IntegerList | Self::BoundedIntegerList(_) => "List<Integer>",
            Self::NumberList => "List<Number>",
            Self::TagList => "List<Tag>",
            Self::ReferenceList => "List<Reference>",
        }
    }

    /// Return the original typed items after checking the declaration's item type.
    pub fn list_items(self, value: &FieldValue) -> Option<Vec<FieldValue>> {
        let kind = self.item_type()?;
        let items = match value {
            FieldValue::Texts(texts) => texts.iter().cloned().map(FieldValue::Text).collect(),
            FieldValue::Values(values) => values.clone(),
            _ => return None,
        };
        items
            .iter()
            .all(|item| kind.display(item).is_some())
            .then_some(items)
    }

    /// Text lists use the existing view representation, including the shared empty array.
    pub fn collect_list(self, items: impl IntoIterator<Item = FieldValue>) -> Option<FieldValue> {
        let kind = self.item_type()?;
        let mut values = Vec::new();
        for item in items {
            kind.display(&item)?;
            values.push(item);
        }
        let texts: Option<Vec<_>> = values
            .iter()
            .map(|value| match value {
                FieldValue::Text(text) => Some(text.clone()),
                _ => None,
            })
            .collect();
        Some(match texts {
            Some(texts) => FieldValue::Texts(texts),
            None => FieldValue::Values(values),
        })
    }

    pub fn list_parse(self, draft: &str) -> Option<FieldValue> {
        let items: Vec<FieldValue> = serde_json::from_str(draft).ok()?;
        self.collect_list(items)
    }

    pub fn list_display(self, value: &FieldValue) -> Option<String> {
        serde_json::to_string(&self.list_items(value)?).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_names_and_choices_identify_the_item_type() {
        for (list, item) in [
            (ValueType::StringList, ValueType::String),
            (ValueType::BooleanList, ValueType::Boolean),
            (ValueType::IntegerList, ValueType::Integer),
            (ValueType::NumberList, ValueType::Number),
            (ValueType::TagList, ValueType::Tag),
            (ValueType::ReferenceList, ValueType::Reference),
            (ValueType::PropertyList, ValueType::Property),
            (ValueType::CommandList, ValueType::Command),
            (ValueType::ActionList, ValueType::Action),
            (ValueType::RuleList, ValueType::Rule),
            (ValueType::ArgumentList, ValueType::Argument),
            (ValueType::NodeList, ValueType::Node),
            (ValueType::ValueList, ValueType::Value),
        ] {
            assert_eq!(list.type_name(), format!("List<{}>", item.type_name()));
            assert_eq!(list.item_type(), Some(item));
            assert_eq!(list.choice_kind(), item);
            assert_eq!(item.choice_kind(), item);
            assert_eq!(item.item_type(), None);
            assert_eq!(item.list_parse("[]"), None);
            assert_eq!(list.list_parse("[]"), Some(FieldValue::Texts(vec![])));
            assert_eq!(
                list.list_display(&FieldValue::Texts(vec![])).as_deref(),
                Some("[]")
            );
        }
    }

    #[test]
    fn each_item_type_round_trips_in_order_with_its_native_scalars() {
        let samples = [
            (
                ValueType::ActionList,
                r#"["@set-property system.root.name","@delete-node"]"#,
                FieldValue::Texts(vec![
                    "@set-property system.root.name".into(),
                    "@delete-node".into(),
                ]),
            ),
            (
                ValueType::ArgumentList,
                r#"["child-type","position"]"#,
                FieldValue::Texts(vec!["child-type".into(), "position".into()]),
            ),
            (
                ValueType::NodeList,
                r#"["a.md#Heading","b.md#Other"]"#,
                FieldValue::Texts(vec!["a.md#Heading".into(), "b.md#Other".into()]),
            ),
            (
                ValueType::ValueList,
                r#"["7",7,false,"done",1.25]"#,
                FieldValue::Values(vec![
                    FieldValue::Text("7".into()),
                    FieldValue::Integer(7),
                    FieldValue::Flag(false),
                    FieldValue::Text("done".into()),
                    FieldValue::Number(1.25),
                ]),
            ),
            (
                ValueType::StringList,
                r#"["a,b","","@[literal]","a,b","line\nend"]"#,
                FieldValue::Texts(
                    ["a,b", "", "@[literal]", "a,b", "line\nend"]
                        .map(String::from)
                        .to_vec(),
                ),
            ),
            (
                ValueType::TagList,
                r#"["review","rust.fn"]"#,
                FieldValue::Texts(["review", "rust.fn"].map(String::from).to_vec()),
            ),
            (
                ValueType::ReferenceList,
                r#"["@[a.md#one, two]","@[b.md]"]"#,
                FieldValue::Texts(["@[a.md#one, two]", "@[b.md]"].map(String::from).to_vec()),
            ),
            (
                ValueType::BooleanList,
                "[false,true,false]",
                FieldValue::Values(vec![
                    FieldValue::Flag(false),
                    FieldValue::Flag(true),
                    FieldValue::Flag(false),
                ]),
            ),
            (
                ValueType::IntegerList,
                "[-9223372036854775808,0,18446744073709551615]",
                FieldValue::Values(vec![
                    FieldValue::Integer(i64::MIN),
                    FieldValue::Integer(0),
                    FieldValue::Unsigned(u64::MAX),
                ]),
            ),
            (
                ValueType::NumberList,
                "[-1,0.125,18446744073709551615]",
                FieldValue::Values(vec![
                    FieldValue::Integer(-1),
                    FieldValue::Number(0.125),
                    FieldValue::Unsigned(u64::MAX),
                ]),
            ),
        ];
        for (list, json, expected) in samples {
            assert_eq!(list.list_parse(json).as_ref(), Some(&expected));
            assert_eq!(list.list_display(&expected).as_deref(), Some(json));
            assert_eq!(
                list.list_items(&expected)
                    .and_then(|items| list.collect_list(items)),
                Some(expected)
            );
        }
    }

    #[test]
    fn finite_number_items_round_trip_at_the_float_boundaries() {
        let kind = ValueType::NumberList;
        let numbers = [f64::MIN, f64::MIN_POSITIVE, f64::from_bits(1), f64::MAX];
        let value = FieldValue::Values(numbers.into_iter().map(FieldValue::Number).collect());
        let saved = kind.list_display(&value).expect("finite JSON numbers");
        assert_eq!(kind.list_parse(&saved), Some(value));
    }

    #[test]
    fn rejects_incompatible_items_and_non_array_drafts() {
        for (list, draft) in [
            (ValueType::IntegerList, "[18446744073709551616]"),
            (ValueType::IntegerList, "[-9223372036854775809]"),
            (ValueType::IntegerList, "[1.5]"),
            (ValueType::IntegerList, r#"[1,"2"]"#),
            (ValueType::BooleanList, "[0]"),
            (ValueType::BooleanList, r#"["false"]"#),
            (ValueType::StringList, r#"[["inside"]]"#),
            (ValueType::StringList, r#""a,b""#),
            (ValueType::StringList, "[item]"),
            (ValueType::TagList, r#"[""]"#),
            (ValueType::ReferenceList, r#"["@[missing-end"]"#),
            (ValueType::NumberList, "[1e400]"),
            (ValueType::NumberList, "[null]"),
            (ValueType::ValueList, r#"["ok",{"nested":true}]"#),
            (ValueType::ActionList, r#"["plain text"]"#),
            (ValueType::ArgumentList, r#"[""]"#),
            (ValueType::NodeList, r#"[" "]"#),
        ] {
            assert_eq!(list.list_parse(draft), None, "{list:?} {draft}");
        }
        for item in [
            FieldValue::Number(f64::NAN),
            FieldValue::Number(f64::INFINITY),
            FieldValue::Values(vec![]),
        ] {
            let list = ValueType::NumberList;
            assert_eq!(
                list.list_display(&FieldValue::Values(vec![item.clone()])),
                None
            );
            assert_eq!(list.collect_list([item]), None);
        }
    }
}
