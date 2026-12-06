use std::collections::BTreeSet;
use std::io;

use serde::Serialize;

use super::ActionParameter;
use crate::view::FieldValue;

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
    pub fn parameters(placements: &[Self]) -> [ActionParameter; 2] {
        let parameter = |name: &str, values: BTreeSet<&str>| ActionParameter {
            allowed_values: Some(
                values
                    .into_iter()
                    .map(|value| FieldValue::Text(value.into()))
                    .collect(),
            ),
            ..ActionParameter::required(name, None)
        };
        [
            parameter(
                "direction",
                placements.iter().map(|p| p.direction.as_str()).collect(),
            ),
            parameter(
                "sibling",
                placements.iter().map(|p| p.sibling.as_str()).collect(),
            ),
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
