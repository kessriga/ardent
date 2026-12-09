use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

use super::computed::valid_property_name;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Text(String),
    Label,
    Property(String),
}

/// A parsed string property template. Substituted values are always displayed literally.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameTemplate(Vec<Part>);

/// Why a string property template could not be parsed or rendered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameTemplateError {
    UnclosedPlaceholder,
    InvalidPlaceholder(String),
    MissingProperty(String),
    NameTooLong,
}

impl fmt::Display for NameTemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnclosedPlaceholder => f.write_str("unclosed placeholder in string template"),
            Self::InvalidPlaceholder(name) => {
                write!(f, "invalid placeholder {name:?} in string template")
            }
            Self::MissingProperty(name) => {
                write!(f, "missing property {name:?} in string template")
            }
            Self::NameTooLong => f.write_str("expanded string exceeds 64 KiB"),
        }
    }
}

impl Error for NameTemplateError {}

impl NameTemplate {
    pub fn parse(mut text: &str) -> Result<Self, NameTemplateError> {
        let mut parts = Vec::new();
        while let Some((literal, after_dollar)) = text.split_once('$') {
            if !literal.is_empty() {
                parts.push(Part::Text(literal.to_owned()));
            }
            if let Some(rest) = after_dollar.strip_prefix('$') {
                parts.push(Part::Text("$".to_owned()));
                text = rest;
                continue;
            }
            let (name, rest) = if let Some(braced) = after_dollar.strip_prefix('{') {
                braced
                    .split_once('}')
                    .ok_or(NameTemplateError::UnclosedPlaceholder)?
            } else {
                let end = after_dollar
                    .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .unwrap_or(after_dollar.len());
                after_dollar.split_at(end)
            };
            if !valid_property_name(name) {
                return Err(NameTemplateError::InvalidPlaceholder(name.to_owned()));
            }
            parts.push(if name == "label" {
                Part::Label
            } else {
                Part::Property(name.to_owned())
            });
            text = rest;
        }
        if !text.is_empty() {
            parts.push(Part::Text(text.to_owned()));
        }
        Ok(Self(parts))
    }

    /// Other properties needed to display this template. The ordinary label is supplied separately.
    pub fn references(&self) -> impl Iterator<Item = &str> {
        self.0.iter().filter_map(|part| match part {
            Part::Property(name) => Some(name.as_str()),
            _ => None,
        })
    }

    pub fn render(
        &self,
        label: &str,
        properties: &BTreeMap<String, String>,
    ) -> Result<String, NameTemplateError> {
        self.render_with(label, |name| properties.get(name).map(String::as_str))
    }

    /// Read substitutions on demand so large unrelated property values need no copies.
    pub fn render_with<'a>(
        &self,
        label: &str,
        mut property: impl FnMut(&str) -> Option<&'a str>,
    ) -> Result<String, NameTemplateError> {
        let mut output = String::new();
        for part in &self.0 {
            let value = match part {
                Part::Text(text) => text.as_str(),
                Part::Label => label,
                Part::Property(name) => property(name)
                    .ok_or_else(|| NameTemplateError::MissingProperty(name.clone()))?,
            };
            if value.len() > 64 * 1024 - output.len() {
                return Err(NameTemplateError::NameTooLong);
            }
            output.push_str(value);
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_values_cannot_expand_beyond_the_display_limit() -> Result<(), NameTemplateError> {
        let template = NameTemplate::parse("$label$label")?;
        assert_eq!(
            template.render(&"x".repeat(32 * 1024 + 1), &BTreeMap::new()),
            Err(NameTemplateError::NameTooLong)
        );
        Ok(())
    }

    #[test]
    fn interpolates_progress_and_keeps_replacement_text_literal() -> Result<(), NameTemplateError> {
        let values = BTreeMap::from([
            ("checked_count".into(), "3".into()),
            ("task_count".into(), "5".into()),
            ("total-checked".into(), "$other".into()),
        ]);
        let name = NameTemplate::parse("$label [$checked_count/$task_count]")?;
        assert_eq!(name.render("Install", &values)?, "Install [3/5]");
        let escaped = NameTemplate::parse("${label} $$${total-checked} ✓")?;
        assert_eq!(
            escaped.render("Install $HOME.2", &values)?,
            "Install $HOME.2 $$other ✓"
        );
        Ok(())
    }

    #[test]
    fn reports_missing_properties_and_malformed_placeholders() -> Result<(), NameTemplateError> {
        let template = NameTemplate::parse("prefix $missing suffix")?;
        let error = template
            .render("Heading", &BTreeMap::new())
            .expect_err("missing property");
        assert_eq!(error, NameTemplateError::MissingProperty("missing".into()));
        assert_eq!(
            NameTemplate::parse("${unclosed"),
            Err(NameTemplateError::UnclosedPlaceholder)
        );
        for (invalid, name) in [
            ("$", ""),
            ("$2", "2"),
            ("${}", ""),
            ("${two names}", "two names"),
            ("$é", ""),
        ] {
            assert_eq!(
                NameTemplate::parse(invalid),
                Err(NameTemplateError::InvalidPlaceholder(name.into())),
                "{invalid}"
            );
        }
        Ok(())
    }
}
