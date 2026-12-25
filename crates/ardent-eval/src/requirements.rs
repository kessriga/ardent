//! Check effective values after resolution. A prototype may defer a contribution to its instances.
use crate::ResolvedFile;
use ardent_core::tags::{Calculation, RequiredValueError, ResolvedProperty};

/// A prototype can leave an input for its instances or supply a formula that only a node can run.
pub(super) fn tag_failure(property: &ResolvedProperty) -> Option<RequiredValueError> {
    match property.required().err()? {
        RequiredValueError::MissingNodeInput(_) => None,
        RequiredValueError::MissingInput if property.local.is_none() => None,
        RequiredValueError::Missing
            if property.local.is_none()
                && (property.read_contribution
                    || property.calculation != Some(Calculation::Formula)) =>
        {
            None
        }
        error => Some(error),
    }
}

impl ResolvedFile {
    fn required_property(
        &self,
        node: usize,
        key: &str,
    ) -> Result<&ResolvedProperty, RequiredValueError> {
        self.property(node, key)?.ok_or_else(|| {
            RequiredValueError::Invalid(
                "required calculation or provider has no valid result".into(),
            )
        })
    }

    pub fn check_required(&self, node: usize, key: &str) -> Result<(), RequiredValueError> {
        self.required_property(node, key)?.required().map(drop)
    }

    pub fn receiver_index(&self, path: &str) -> Result<usize, String> {
        self.outline
            .nodes
            .iter()
            .position(|node| node.path == path)
            .ok_or_else(|| format!("Missing receiver {path}"))
    }
}

#[cfg(test)]
mod tests {
    use crate::predicates;
    use ardent_core::config::Config;

    #[test]
    fn a_prototype_may_defer_an_input_but_an_unconditionally_empty_result_fails()
    -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      direct: {type: string, formula: 'this.value'}
      deferred: {type: string, formula: 'this.value == null ? "" : this.value'}
      guarded: {type: string, formula: 'this.value == null ? null : node.name + this.value'}
      empty: {type: string, formula: '""'}
      title: {type: string, formula: 'node.name'}
    requires: [review.direct, review.deferred, review.guarded, review.empty, review.title]
"#,
        )?
        .tag_definitions;
        let failures = predicates::tag_failures(&defs, &defs)?;
        assert_eq!(
            failures
                .keys()
                .map(|(_, key)| key.as_str())
                .collect::<Vec<_>>(),
            ["review.empty"]
        );
        Ok(())
    }

    #[test]
    fn a_required_tag_formula_can_defer_an_absolute_node_read()
    -> Result<(), Box<dyn std::error::Error>> {
        let yaml = r#"schema: 1
tag-definitions:
  review:
    properties:
      score: {type: integer, formula: 'children.size()'}
    requires: [review.score]
"#;
        for expr in [
            ".children.size()",
            ".descendants.size()",
            ".entity.name.size()",
            "[1].map(node,.node.name.size())[0]",
        ] {
            let proposed =
                Config::from_yaml(&yaml.replace("children.size()", expr))?.tag_definitions;
            assert!(predicates::tag_failures(&proposed, &proposed)?.is_empty());
        }
        Ok(())
    }
}
