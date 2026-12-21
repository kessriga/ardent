//! Evaluate supplied node and tag facts without a terminal or project discovery.
//!
//! Bind one revision with [`ResolvedFile::bind`]. [`Rules::resolve`] uses the supplied source, stored entries,
//! provider functions and failures. Read the typed result with [`ResolvedFile::property`] and its origins
//! with [`ResolvedFile::origin`]. Use [`Rules::resolve_tags`] once per catalog revision.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ardent_core::tags::{TagDefinitions, ValueType};
use ardent_core::view::ViewEntry;
use ardent_format::{CelEngine, FormatPlugin, Formula, FunctionSignature, ValuePlugins};

pub mod inherited;
mod inputs;
pub mod predicates;
pub mod requirements;

use inputs::Inputs;
mod defaults;
mod file;
mod source_inputs;
pub use defaults::{ChildDefault, Defaults};
pub use file::{ProviderFields, ResolvedFile};
pub use source_inputs::{ProviderErrors, SourceInputs, StoredInputs};

/// Current node paths and their tag assignments, supplied once per project revision.
pub type ReferenceTargets = BTreeMap<String, ReferenceTarget>;

/// Whether evaluation can produce a reference that needs checking against the project revision.
pub fn needs_reference_targets<'a>(
    definitions: &TagDefinitions,
    mut entries: impl Iterator<Item = &'a ViewEntry>,
) -> bool {
    definitions
        .reference_properties()
        .any(|(_, def)| definitions.custom_formula(&def).is_some())
        || definitions.computed_expressions().any(|(key, _)| {
            definitions
                .declared_property_definition(key)
                .and_then(|def| def.kind())
                .is_some_and(|kind| kind.choice_kind() == ValueType::Reference)
        })
        || entries.any(|entry| {
            entry
                .properties
                .values()
                .any(|member| member.declared_type().kind().choice_kind() == ValueType::Reference)
        })
}

#[derive(Clone, PartialEq, Eq)]
pub struct ReferenceTarget {
    pub type_tag: String,
    pub assigned: Vec<String>,
}

impl ReferenceTarget {
    pub fn accepts(&self, required: Option<&str>, definitions: &TagDefinitions) -> bool {
        required.is_none_or(|tag| definitions.matches_tag(&self.type_tag, &self.assigned, tag))
    }
}

/// Verified providers and declarations supplied by the host. Evaluation never discovers project files.
pub trait Environment {
    fn definitions(&self) -> &TagDefinitions;
    fn reference_targets(&self) -> Arc<ReferenceTargets> {
        Arc::default()
    }
    fn formats(&self) -> &[FormatPlugin] {
        &[]
    }
    fn values(&self) -> ValuePlugins {
        ValuePlugins::default()
    }
    fn compilation_dir(&self) -> Option<&Path> {
        None
    }
}

impl Environment for TagDefinitions {
    fn definitions(&self) -> &Self {
        self
    }
}

// Divide each document load's fuel among its active formulas so a costly property cannot starve its peers.
const DOCUMENT_FUEL: u64 = 240_000_000;

#[derive(Default)]
pub struct Rules {
    /// Consumed by the next file or tag resolution.
    pub draft: requirements::DraftInputs,
    pub reference_targets: Arc<ReferenceTargets>,
    pub values: ValuePlugins,
    programs: BTreeMap<String, Result<Formula, String>>,
    signatures: Vec<FunctionSignature>,
    engine: Option<Result<CelEngine, String>>,
    cache_dir: Option<PathBuf>,
}

impl Rules {
    fn compiled(&mut self, text: &str) -> Result<&mut Formula, String> {
        let result = self.programs.entry(text.to_owned()).or_insert_with(|| {
            let engine = self.engine.get_or_insert_with(|| {
                CelEngine::new(self.cache_dir.as_deref()).map_err(|e| e.to_string())
            });
            engine
                .as_ref()
                .map_err(Clone::clone)?
                .with_values(self.values.clone())
                .compile_with_functions(text, &self.signatures)
                .map_err(|e| e.to_string())
        });
        result.as_mut().map_err(|error| error.clone())
    }

    pub fn set_values(&mut self, values: ValuePlugins) {
        if self.values.types().next().is_some() || values.types().next().is_some() {
            self.programs.clear();
        }
        self.values = values;
    }

    pub fn set_cache_dir(&mut self, cache_dir: Option<&Path>) {
        if self.cache_dir.as_deref() != cache_dir {
            self.engine = None;
            self.programs.clear();
            self.cache_dir = cache_dir.map(Path::to_owned);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SourceInputs, StoredInputs};
    use ardent_core::outline::{Outline, ScannedNode};
    use ardent_core::properties::Property;
    use std::sync::Arc;

    #[test]
    fn child_positions_and_keyed_content_follow_the_refreshed_outline()
    -> Result<(), Box<dyn std::error::Error>> {
        fn entry(name: &str, children: Vec<ScannedNode>) -> ScannedNode {
            ScannedNode {
                kind: "entry".into(),
                label: name.into(),
                declared_name: true,
                range: 0..1,
                label_ranges: vec![],
                children,
            }
        }

        let engine = CelEngine::new(None)?;
        let mut position = engine.compile("children[1].name")?;
        let mut matching = engine.compile(
            "children.filter(c, c.name == node.properties['key-name']).only().properties.content",
        )?;
        let mut count = engine.compile("children.size()")?;
        let mut contents =
            engine.compile("children.filter(c, has(c.properties.content)).size()")?;
        let mut descendant_count = engine.compile("descendants.size()")?;
        let source_with_key = || {
            let mut source = SourceInputs::default();
            Arc::make_mut(&mut source.rows).insert(
                0,
                vec![Property {
                    name: "key-name".into(),
                    value: "name".into(),
                    inline: false,
                }],
            );
            source
        };
        let stored = StoredInputs::default();

        for removed in 0..=2 {
            let source_children = [
                entry("metadata", vec![entry("name", vec![])]),
                entry("name", vec![]),
                entry("last", vec![]),
            ];
            let outline =
                Outline::build("yaml", "services.yaml", b"x", &source_children[removed..]);
            let mut source = source_with_key();
            for (index, node) in outline.nodes.iter().enumerate() {
                if node.name() == "name" {
                    let value = if node.path.contains('/') {
                        "nested"
                    } else {
                        "api"
                    };
                    Arc::make_mut(&mut source.rows).insert(
                        index,
                        vec![Property {
                            name: "content".into(),
                            value: value.into(),
                            inline: false,
                        }],
                    );
                    Arc::make_mut(&mut source.declarations)
                        .insert((index, 0), "system.node.content".into());
                }
                source.include_source(index, node, b"x", &Default::default());
            }
            let inputs = Inputs {
                properties: &source,
                source_error: None,
                stored: &stored,
            }
            .for_outline(&outline);
            let evaluate = |program: &mut Formula| -> Result<String, String> {
                let encoded = inputs.encode(0, program.inputs(), ardent_format::CEL_INPUT_BYTES);
                let mut budget = DOCUMENT_FUEL;
                program
                    .evaluate_metered(encoded.read(&mut budget)?, &mut budget)
                    .map_err(|e| e.to_string())
            };
            if removed == 2 {
                assert!(evaluate(&mut position).is_err());
                assert!(evaluate(&mut matching).is_err_and(|err| err.contains("no matching item")));
            } else {
                assert_eq!(
                    evaluate(&mut position)?,
                    if removed == 0 { "name" } else { "last" }
                );
                assert_eq!(evaluate(&mut matching)?, "api");
            }
            assert_eq!(
                evaluate(&mut contents)?,
                if removed == 2 { "0" } else { "1" }
            );
            assert_eq!(evaluate(&mut count)?, (3 - removed).to_string());
            assert_eq!(
                evaluate(&mut descendant_count)?,
                (outline.nodes.len() - 1).to_string()
            );
        }
        for (children, message) in [
            (
                vec![entry("metadata", vec![entry("name", vec![])])],
                "no matching item",
            ),
            (
                vec![entry("name", vec![]), entry("name", vec![])],
                "ambiguous match",
            ),
        ] {
            let outline = Outline::build("yaml", "services.yaml", b"x", &children);
            let source = source_with_key();
            let inputs = Inputs {
                properties: &source,
                source_error: None,
                stored: &stored,
            }
            .for_outline(&outline);
            let encoded = inputs.encode(0, matching.inputs(), ardent_format::CEL_INPUT_BYTES);
            let mut remaining = DOCUMENT_FUEL;
            let error = matching
                .evaluate_metered(encoded.read(&mut remaining)?, &mut remaining)
                .expect_err("summary needs one direct match");
            assert!(error.to_string().contains(message), "{error}");
        }
        Ok(())
    }

    #[test]
    fn source_lookups_charge_only_the_properties_the_formula_reads()
    -> Result<(), Box<dyn std::error::Error>> {
        let bytes = vec![b'x'; ardent_format::CEL_INPUT_BYTES];
        let outline = Outline::build("markdown", "notes.md", &bytes, &[]);
        let mut source = SourceInputs::default();
        source.include_source(0, &outline.nodes[0], &bytes, &Default::default());
        let inputs = Inputs {
            properties: &source,
            stored: &StoredInputs::default(),
            source_error: None,
        };
        let inputs = inputs.for_outline(&outline);
        let engine = CelEngine::new(None)?;
        let evaluate = |expression| {
            let mut remaining = DOCUMENT_FUEL;
            let mut formula = engine.compile(expression).map_err(|e| e.to_string())?;
            let encoded = inputs.encode(0, formula.inputs(), inputs::byte_limit(remaining));
            formula
                .evaluate_metered(encoded.read(&mut remaining)?, &mut remaining)
                .map_err(|e| e.to_string())
        };
        assert_eq!(
            evaluate("node.properties['source-range'].end")?,
            bytes.len().to_string()
        );
        for expression in [
            "node.properties.content",
            "size(node.properties)",
            "node.properties[node.label]",
        ] {
            assert!(
                evaluate(expression).is_err_and(|error| error.contains("1 MiB")),
                "{expression}"
            );
        }
        Ok(())
    }
}
