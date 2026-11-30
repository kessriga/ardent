use std::collections::BTreeMap;

use serde::Deserialize;

use super::ConfigError;

/// Project rules indexed by format plugin name and then node kind.
pub type ComputedRules = BTreeMap<String, BTreeMap<String, ComputedRule>>;

/// CEL expressions for one kind of node and its optional outline name template.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComputedRule {
    pub properties: BTreeMap<String, String>,
    pub name: Option<String>,
}

pub(super) fn validate(rules: &ComputedRules) -> Result<(), ConfigError> {
    for (format, kinds) in rules {
        super::check_plugin_name(format)?;
        for (kind, rule) in kinds {
            for name in rule.properties.keys() {
                if name == "label" {
                    return Err(ConfigError::InvalidComputed(format!(
                        "computed.{format}.{kind}: property name 'label' is reserved for the ordinary outline label"
                    )));
                }
                if !valid_property_name(name) {
                    return Err(ConfigError::InvalidComputed(format!(
                        "computed.{format}.{kind}: invalid property name {name:?}"
                    )));
                }
            }
        }
    }
    Ok(())
}

pub(super) fn valid_property_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computed_property_names() {
        for name in ["checked", "task_count", "_due", "Count2", "total-checked"] {
            assert!(valid_property_name(name), "{name}");
        }
        for name in ["", "9count", "-count", "two counts", "count.total", "café"] {
            assert!(!valid_property_name(name), "{name}");
        }
    }
}
