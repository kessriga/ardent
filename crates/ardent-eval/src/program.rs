//! Bind names once for declaration checking and execution.
use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use ardent_core::commands::Operation;
use ardent_core::tags::{
    FormulaOrigin, Members, PropertyExpression, ResolvedRule, ScannerRoot, TagDefinitions,
    ValueType, local,
};
use ardent_format::{CelAtom, CelDeclaration, CelEntityKind, CelScope, CelType, CelUsage};

use crate::{inherited, predicates};

type Bindings = BTreeMap<String, String>;

struct Catalog {
    declarations: Arc<Vec<CelDeclaration>>,
    qualified: Arc<BTreeMap<String, CelType>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Program {
    pub text: String,
    pub scope: Arc<CelScope>,
}

pub(super) fn argument(kind: ValueType) -> CelType {
    let entity = match kind.item_type().unwrap_or(kind) {
        ValueType::Property => CelEntityKind::Property,
        ValueType::Tag => CelEntityKind::Tag,
        ValueType::Action => CelEntityKind::Action,
        _ => return kind.into(),
    };
    CelType {
        item: CelAtom::Entity(entity),
        is_list: kind.item_type().is_some(),
    }
}

impl Catalog {
    fn new(defs: &TagDefinitions) -> Self {
        let mut qualified = BTreeMap::new();
        let mut declarations: Vec<_> = Operation::host_actions()
            .map(|verb| CelDeclaration {
                kind: CelEntityKind::Action,
                name: verb.name("").into(),
                metadata: vec![("system.root.description".into(), verb.description().into())],
            })
            .collect();
        for owner in defs.tag_names() {
            let metadata: Vec<_> = defs
                .tag_description(owner)
                .map(|d| ("system.root.description".into(), d.to_owned()))
                .into_iter()
                .collect();
            if defs.matches_tag(owner, &[], "system.action") {
                declarations.push(CelDeclaration {
                    kind: CelEntityKind::Action,
                    name: owner.into(),
                    metadata: metadata.clone(),
                });
            }
            declarations.push(CelDeclaration {
                kind: CelEntityKind::Tag,
                name: owner.into(),
                metadata,
            });
            for key in defs.declared_property_keys(owner) {
                let definition = defs.declared_property_definition(&key);
                if let Some(kind) = definition.as_ref().and_then(|d| d.kind()) {
                    qualified.insert(key.clone(), CelType::from(kind));
                }
                let metadata = definition
                    .and_then(|d| {
                        defs.formula(&d)
                            .map(|f| ("system.property.formula".into(), f.to_owned()))
                    })
                    .into_iter()
                    .collect();
                declarations.push(CelDeclaration {
                    kind: CelEntityKind::Property,
                    name: key,
                    metadata,
                });
            }
        }
        Self {
            declarations: Arc::new(declarations),
            qualified: Arc::new(qualified),
        }
    }
}

fn properties(
    qualified: &BTreeMap<String, CelType>,
    bindings: &Bindings,
    local: Option<&Members>,
) -> Vec<(String, CelType)> {
    let mut fields = BTreeMap::new();
    if let Some(members) = local {
        for (name, member) in members.iter() {
            if let Some(id) = bindings.get(name) {
                fields.insert(id.clone(), CelType::from(member.declared_type().kind()));
            }
        }
    }
    for (name, id) in bindings {
        if let Some(kind) = fields.get(id).or_else(|| qualified.get(id)) {
            fields.insert(name.clone(), kind.clone());
        }
    }
    fields.into_iter().collect()
}

impl Program {
    pub fn is_local(&self) -> bool {
        self.scope
            .bindings
            .keys()
            .any(|name| local::name(name).is_some())
    }
}

// One pass over a fixed catalog or document. A local owner belongs to one view entry.
pub(super) struct Scopes<'a> {
    pub defs: &'a TagDefinitions,
    catalog: Rc<OnceCell<Catalog>>,
    owners: BTreeMap<String, Owner<'a>>,
}

pub(super) struct Owner<'a> {
    defs: &'a TagDefinitions,
    catalog: Rc<OnceCell<Catalog>>,
    pub bindings: Arc<Bindings>,
    local: Option<&'a Members>,
    schemas: BTreeMap<CelUsage, Arc<CelScope>>,
}

impl<'a> Scopes<'a> {
    pub fn new(defs: &'a TagDefinitions) -> Self {
        Self {
            defs,
            catalog: Rc::default(),
            owners: BTreeMap::new(),
        }
    }

    pub fn tag(&mut self, owner: &str) -> &mut Owner<'a> {
        let defs = self.defs;
        self.bind(owner, None, || inherited::scope_keys(defs, owner, &[]))
    }

    pub fn bind(
        &mut self,
        owner: &str,
        local: Option<&'a Members>,
        bindings: impl FnOnce() -> Bindings,
    ) -> &mut Owner<'a> {
        self.owners
            .entry(owner.to_owned())
            .or_insert_with(|| Owner {
                defs: self.defs,
                catalog: Rc::clone(&self.catalog),
                bindings: Arc::new(bindings()),
                local,
                schemas: BTreeMap::new(),
            })
    }

    pub fn for_each_rule(
        &mut self,
        mut visit: impl FnMut(&mut Scopes<'_>, ResolvedRule<'_>, Option<ScannerRoot<'_>>),
    ) {
        for rule in self.defs.catalog_rules() {
            visit(self, rule, None);
        }
        for root in self.defs.scanner_roots() {
            let mut rules = root.rules().peekable();
            if rules.peek().is_none() {
                continue;
            }
            let local = root.bind(self.defs);
            let mut scopes = Scopes::new(&local);
            for rule in rules {
                visit(&mut scopes, rule, Some(root));
            }
        }
    }

    pub fn rule(&mut self, rule: ResolvedRule<'_>) -> Program {
        let purpose = match rule.action {
            None => CelUsage::Invariant,
            Some(id) => CelUsage::Precondition(
                predicates::parameters(self.defs, id)
                    .into_iter()
                    .map(|(name, kind)| (name, argument(kind)))
                    .collect(),
            ),
        };
        self.tag(rule.owner).program(&rule.rule.formula, purpose)
    }
}

impl Owner<'_> {
    pub fn formula(&mut self, text: &str, kind: ValueType) -> Program {
        self.program(text, CelUsage::Property(kind.into()))
    }

    pub fn property(
        &mut self,
        expression: PropertyExpression,
        kind: ValueType,
        origin: FormulaOrigin,
    ) -> PropertyExpression<Program> {
        let purpose = match expression {
            PropertyExpression::Formula(_) => match origin {
                FormulaOrigin::Property => CelUsage::Property(kind.into()),
                FormulaOrigin::Computed => CelUsage::Legacy(kind.into()),
            },
            PropertyExpression::ConditionalTemplate { .. } => CelUsage::Guard,
            PropertyExpression::Template(text) => return PropertyExpression::Template(text),
        };
        expression.map_cel(|text| self.program(text, purpose))
    }

    fn program(&mut self, text: impl Into<String>, purpose: CelUsage) -> Program {
        let scope = self.schemas.entry(purpose).or_insert_with_key(|purpose| {
            let catalog = self.catalog.get_or_init(|| Catalog::new(self.defs));
            Arc::new(CelScope {
                declarations: Arc::clone(&catalog.declarations),
                bindings: Arc::clone(&self.bindings),
                properties: properties(&catalog.qualified, &self.bindings, self.local),
                qualified: Arc::clone(&catalog.qualified),
                purpose: purpose.clone(),
            })
        });
        Program {
            text: text.into(),
            scope: Arc::clone(scope),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CompilationError, Rules, inherited::RequirementValidator};
    use ardent_core::config::Config;
    use ardent_format::{CelError, FunctionResult, FunctionSignature};

    #[test]
    fn diagnostics_preserve_leading_lines_and_indentation() -> Result<(), Box<dyn std::error::Error>>
    {
        for (formula, cause) in [
            ("node.name + 1", "no matching overload"),
            ("union(this)", "union requires a list"),
            ("union( this )", "union requires a list"),
        ] {
            let defs = Config::from_yaml(&format!(
                r#"schema: 1
tag-definitions:
  issue:
    properties:
      score: {{type: integer, formula: "\n   {formula}"}}
"#
            ))?
            .tag_definitions;
            let error = RequirementValidator::new(&defs)
                .catalog(&defs, &defs)
                .expect_err(formula);
            assert!(
                error.contains("line 2, column 4") && error.contains(cause),
                "{error}"
            );
        }
        Ok(())
    }

    #[test]
    fn saved_formula_errors_allow_repair_but_fail_sync_and_new_edits()
    -> Result<(), Box<dyn std::error::Error>> {
        let yaml = "schema: 1\ntag-definitions:\n  issue:\n    properties: {count: {type: integer, formula: '7'}}\n";
        let good = Config::from_yaml(yaml)?.tag_definitions;
        let mut validator = RequirementValidator::new(&good);
        for (text, reason) in [
            ("union(this)", "union"),
            ("union(this).size()", "union"),
            ("node.?name == {}.?missing ? 0 : 4", "unsupported syntax"),
        ] {
            let bad = Config::from_yaml(&yaml.replace("7", text))?.tag_definitions;
            let err = validator.catalog(&bad, &bad).expect_err(text);
            assert!(err.contains("issue.count") && err.contains(reason), "{err}");
            assert!(validator.catalog(&bad, &good).is_err());
            validator.catalog(&good, &bad)?;
        }
        Ok(())
    }

    #[test]
    fn checks_successes_and_failures_in_both_orders() -> Result<(), Box<dyn std::error::Error>> {
        let yaml = r#"schema: 1
tag-definitions:
  issue:
    properties:
      score: integer
      total: {type: integer, formula: 'node.properties.score + 1'}
  review:
    base: issue
    properties:
      score: string
      next: {type: integer, formula: "node.properties.score + 1"}
"#;
        let broken = Config::from_yaml(yaml)?.tag_definitions;
        let repaired = Config::from_yaml(&yaml.replace(
            "\"node.properties.score + 1\"",
            "\"node.properties['issue.score'] + 1\"",
        ))?
        .tag_definitions;
        let changed =
            Config::from_yaml(&yaml.replace("score: integer", "score: string"))?.tag_definitions;
        for order in [[&broken, &repaired], [&repaired, &broken]] {
            let mut validator = RequirementValidator::new(&repaired);
            for defs in order.into_iter().cycle().take(4) {
                let error = validator.catalog(defs, &repaired).err();
                if std::ptr::eq(defs, &broken) {
                    let reason = error.ok_or("expected a String operand error")?;
                    assert!(
                        reason.contains("review.next") && !reason.contains("issue.total"),
                        "{reason}"
                    );
                } else {
                    assert_eq!(error, None);
                }
            }
            assert!(validator.catalog(&changed, &repaired).is_err());
            validator.catalog(&repaired, &broken)?;
        }
        Ok(())
    }

    #[test]
    fn catalog_checks_the_result_that_the_property_can_store()
    -> Result<(), Box<dyn std::error::Error>> {
        let config = |kind, expression| {
            Config::from_yaml(&format!(
                "schema: 1\ntag-definitions:\n  issue:\n    properties:\n      result: {{type: {kind}, formula: \"{expression}\"}}\n"
            ))
        };
        let mut validator = RequirementValidator::new(&TagDefinitions::default());
        for kind in ["value", "dyn", "node"] {
            for expression in ["[1]", "{'key': 1}", "node"] {
                let defs = config(kind, expression)?.tag_definitions;
                let err = validator.catalog(&defs, &defs).expect_err(expression);
                assert!(
                    err.contains("issue.result") && err.contains("line 1"),
                    "{err}"
                );
            }
            let scalar = config(kind, "1")?.tag_definitions;
            assert_eq!(validator.catalog(&scalar, &scalar).is_ok(), kind != "node");
            let text = config(kind, "'text'")?.tag_definitions;
            validator.catalog(&text, &text)?;
        }
        Ok(())
    }

    #[test]
    fn binding_preserves_the_authored_expression() {
        let defs = TagDefinitions::default();
        let mut scopes = Scopes::new(&defs);
        let owner = scopes.tag("issue");
        for expression in [
            PropertyExpression::Formula("node.name".to_owned()),
            PropertyExpression::Template("$name".to_owned()),
            PropertyExpression::ConditionalTemplate {
                when: "node.in_section".to_owned(),
                template: "$name".to_owned(),
            },
        ] {
            let bound = owner.property(
                expression.clone(),
                ValueType::String,
                FormulaOrigin::Computed,
            );
            match &bound {
                PropertyExpression::Formula(p) => {
                    assert!(matches!(p.scope.purpose, CelUsage::Legacy(_)))
                }
                PropertyExpression::ConditionalTemplate { when, .. } => {
                    assert_eq!(when.scope.purpose, CelUsage::Guard)
                }
                PropertyExpression::Template(_) => assert!(bound.cel().is_none()),
            }
            assert_eq!(bound.map_cel(|p| p.text), expression);
        }
    }

    #[test]
    fn reuse_depends_on_result_policy_and_signature() -> Result<(), Box<dyn std::error::Error>> {
        let defs = TagDefinitions::default();
        let mut scopes = Scopes::new(&defs);
        let owner = scopes.tag("issue");
        let text = owner.formula("node.name", ValueType::String);
        let expression = PropertyExpression::Formula(text.text.clone());
        let declared = owner.property(
            expression.clone(),
            ValueType::String,
            FormulaOrigin::Property,
        );
        let computed = owner.property(expression, ValueType::String, FormulaOrigin::Computed);
        assert_eq!(declared.cel(), Some(&text));
        assert_ne!(declared, computed);
        let boolean = owner.formula("node.name", ValueType::Boolean);
        assert!(Arc::ptr_eq(&text.scope.bindings, &boolean.scope.bindings));
        assert!(!Arc::ptr_eq(&text.scope, &boolean.scope));
        let mut rules = Rules::default();
        let mut previous = None;
        for _ in 0..2 {
            rules.compiled(&text)?;
            let Err(CompilationError::Cel(cause)) = rules.compiled(&boolean) else {
                return Err("expected a CEL compilation error".into());
            };
            assert!(
                matches!(cause.as_ref(), CelError::Compile(reason) if reason.contains("Boolean"))
            );
            if let Some(first) = previous.replace(Arc::clone(&cause)) {
                assert!(Arc::ptr_eq(&first, &cause));
            }
        }
        assert_eq!(rules.programs.len(), 2);
        let provider = owner.formula("format.level(node) + 1", ValueType::Integer);
        let mut action = |kind: ValueType| {
            owner.program(
                "arguments.answer + 1 > 0",
                CelUsage::Precondition(vec![("answer".into(), kind.into())]),
            )
        };
        rules.compiled(&action(ValueType::Integer))?;
        assert!(rules.compiled(&action(ValueType::String)).is_err());
        for returns in [
            FunctionResult::Integer,
            FunctionResult::Text,
            FunctionResult::Integer,
        ] {
            rules.bind_functions(
                Some("test".into()),
                vec![FunctionSignature {
                    name: "format.level".into(),
                    returns,
                }],
            );
            assert_eq!(
                rules.compiled(&provider).is_ok(),
                returns == FunctionResult::Integer
            );
        }
        Ok(())
    }
}
