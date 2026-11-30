use std::collections::BTreeMap;

use super::computed::valid_property_name;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Text(String),
    Label,
    Property(String),
}

/// A parsed outline name. Substituted values are always displayed literally.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameTemplate(Vec<Part>);

impl NameTemplate {
    pub fn parse(mut text: &str) -> Result<Self, String> {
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
                    .ok_or_else(|| "unclosed placeholder in name template".to_owned())?
            } else {
                let end = after_dollar
                    .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .unwrap_or(after_dollar.len());
                after_dollar.split_at(end)
            };
            if !valid_property_name(name) {
                return Err(format!("invalid placeholder {name:?} in name template"));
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

    pub fn render(
        &self,
        label: &str,
        properties: &BTreeMap<String, String>,
    ) -> Result<String, String> {
        let mut output = String::new();
        for part in &self.0 {
            let value = match part {
                Part::Text(text) => text.as_str(),
                Part::Label => label,
                Part::Property(name) => properties
                    .get(name)
                    .ok_or_else(|| format!("missing property {name:?} in name template"))?,
            };
            if value.len() > 64 * 1024 - output.len() {
                return Err("outline name exceeds 64 KiB".into());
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
    fn repeated_values_cannot_expand_beyond_the_display_limit() -> Result<(), String> {
        let template = NameTemplate::parse("$label$label")?;
        assert!(
            template
                .render(&"x".repeat(32 * 1024 + 1), &BTreeMap::new())
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn interpolates_progress_and_keeps_replacement_text_literal() -> Result<(), String> {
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
    fn reports_missing_properties_and_malformed_placeholders() -> Result<(), String> {
        let template = NameTemplate::parse("prefix $missing suffix")?;
        let error = template
            .render("Heading", &BTreeMap::new())
            .expect_err("missing property");
        assert!(error.contains("missing"));
        for invalid in ["$", "$2", "${}", "${unclosed", "${two names}", "$é"] {
            assert!(NameTemplate::parse(invalid).is_err(), "{invalid}");
        }
        Ok(())
    }
}
