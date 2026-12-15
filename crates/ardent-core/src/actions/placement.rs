use std::io;

use serde::Serialize;

use super::ActionParameter;
use crate::tags::ValueType;
use crate::view::FieldValue;

/// A sibling identifies a position. A parent identifies a receiving scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoveTarget {
    Sibling(SiblingPlacement),
    Parent(String),
}

impl MoveTarget {
    pub fn parse(arguments: &[String]) -> io::Result<Self> {
        match arguments {
            [verb, path] if verb == "into" && !path.is_empty() => Ok(Self::Parent(path.clone())),
            [verb, ..] if verb == "into" => Err(io::Error::other(
                "move-node into requires one destination node path",
            )),
            _ => SiblingPlacement::parse(arguments).map(Self::Sibling),
        }
    }

    pub fn path(&self) -> &str {
        match self {
            Self::Sibling(placement) => &placement.sibling,
            Self::Parent(path) => path,
        }
    }

    pub fn parent_parameters(parents: Vec<String>) -> [ActionParameter; 2] {
        [
            ActionParameter {
                allowed_values: Some(vec![FieldValue::Text("into".into())]),
                ..ActionParameter::required("direction", None)
            },
            ActionParameter {
                value_type: ValueType::NodePath,
                allowed_values: Some(parents.into_iter().map(FieldValue::Text).collect()),
                ..ActionParameter::required("destination", None)
            },
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MoveDirection {
    Before,
    After,
}

impl MoveDirection {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Before => "before",
            Self::After => "after",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SiblingPlacement {
    pub direction: MoveDirection,
    pub sibling: String,
}

impl SiblingPlacement {
    pub fn parameters() -> [ActionParameter; 2] {
        [
            ActionParameter {
                allowed_values: Some(
                    [MoveDirection::Before, MoveDirection::After]
                        .map(|direction| FieldValue::Text(direction.as_str().into()))
                        .into(),
                ),
                ..ActionParameter::required("direction", None)
            },
            ActionParameter {
                value_type: ValueType::NodePath,
                ..ActionParameter::required("sibling", None)
            },
        ]
    }

    pub fn parse(arguments: &[String]) -> io::Result<Self> {
        let [direction, sibling] = arguments else {
            return Err(io::Error::other(
                "move-node requires before or after and a sibling node path",
            ));
        };
        let direction = match direction.as_str() {
            "before" => MoveDirection::Before,
            "after" => MoveDirection::After,
            _ => {
                return Err(io::Error::other(
                    "move-node direction must be before or after",
                ));
            }
        };
        if sibling.is_empty() {
            return Err(io::Error::other("move-node requires a sibling node path"));
        }
        Ok(Self {
            direction,
            sibling: sibling.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_is_a_separate_signature_with_one_destination() -> io::Result<()> {
        let args = ["into".into(), "guide.md".into()];
        assert_eq!(
            MoveTarget::parse(&args)?,
            MoveTarget::Parent(args[1].clone())
        );
        assert!(SiblingPlacement::parse(&args).is_err());
        let [direction, destination] = MoveTarget::parent_parameters(vec![args[1].clone()]);
        assert_eq!(destination.value_type, ValueType::NodePath);
        assert_eq!(
            destination.allowed_values,
            Some(vec![FieldValue::Text(args[1].clone())])
        );
        assert_eq!(
            direction.allowed_values,
            Some(vec![FieldValue::Text("into".into())])
        );
        for invalid in [
            vec!["into".into()],
            vec!["into".into(), String::new()],
            vec!["into".into(), "a".into(), "b".into()],
        ] {
            assert!(MoveTarget::parse(&invalid).is_err());
        }
        let sibling = MoveTarget::parse(&["before".into(), "a.md#B".into()])?;
        assert!(matches!(sibling, MoveTarget::Sibling(_)));
        assert_eq!(sibling.path(), "a.md#B");
        Ok(())
    }

    #[test]
    fn placement_requires_a_direction_and_one_path() -> io::Result<()> {
        for direction in [MoveDirection::Before, MoveDirection::After] {
            let placement =
                SiblingPlacement::parse(&[direction.as_str().into(), "test.md#Section".into()])?;
            assert_eq!(placement.direction, direction);
            assert_eq!(placement.sibling, "test.md#Section");
        }
        for args in [
            vec![],
            vec!["after".into()],
            vec!["below".into(), "a".into()],
            vec!["after".into(), String::new()],
            vec!["after".into(), "a".into(), "b".into()],
        ] {
            assert!(SiblingPlacement::parse(&args).is_err());
        }
        Ok(())
    }
}
