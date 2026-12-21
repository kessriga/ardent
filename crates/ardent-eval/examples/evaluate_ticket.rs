//! Run with `cargo run --locked -p ardent-eval --example evaluate_ticket`.
use std::error::Error;

use ardent_core::config::Config;
use ardent_core::outline::Outline;
use ardent_core::tags::{Calculation, Source};
use ardent_core::view::FieldValue;
use ardent_eval::predicates::ReceiverInputs;
use ardent_eval::{ResolvedFile, Rules};

const KEY: &str = "issue.priority";
const SLOT: (usize, usize) = (0, 0);

const CONFIG: &str = r#"schema: 1
tag-definitions:
  issue:
    properties:
      priority: {type: integer, formula: 'replace(this) * 2'}
    requires: [issue.priority]
  urgent: {base: issue, fields: {issue.priority: 3}}
  review: {base: issue, fields: {issue.priority: 5}}
"#;

fn priority(file: &ResolvedFile) -> Result<i64, Box<dyn Error>> {
    let property = file.property(0, KEY)?.ok_or("missing priority binding")?;
    match property.required()? {
        FieldValue::Integer(value) => Ok(*value),
        _ => Err("expected an integer priority".into()),
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let definitions = Config::from_yaml(CONFIG)?.tag_definitions;
    let mut rules = Rules::default();
    for (tags, local, supplier, expected) in [
        (["urgent", "review"], None, "review", 10),
        (["review", "urgent"], None, "urgent", 6),
        (["urgent", "review"], Some(4), "ticket", 8),
    ] {
        let mut outline = Outline::build("demo", "ticket", b"", &[]);
        outline.nodes[0].type_tag = "system.node".into();
        let assigned = [(0, tags.into_iter().map(String::from).collect())].into();
        let mut file = ResolvedFile::new(outline, definitions.clone(), assigned);
        let contribution = local.map(|value| Some(FieldValue::Integer(value)));
        file.bind(SLOT, KEY.into(), contribution.clone(), None);

        let input = priority(&file)?;
        let origin = file.origin(SLOT).ok_or("missing input origin")?;
        assert_eq!(origin.declaration, "issue");
        assert_eq!(origin.via, tags[0]);
        assert_eq!(origin.sources, [Source::Entity(supplier)]);

        rules.resolve(&mut file, &mut ReceiverInputs::default(), None)?;
        file.check_required(0, KEY)?;
        let result = priority(&file)?;
        let origin = file.origin(SLOT).ok_or("missing result origin")?;
        assert_eq!(origin.sources, [Source::Calculated(Calculation::Formula)]);
        assert_eq!(result, expected);
        let property = file.at(SLOT).ok_or("missing priority")?;
        assert_eq!(property.contribution(), contribution);
        let via = origin.via;
        println!("{KEY} via {via} | {input} from {supplier} | result {result}");
    }
    Ok(())
}
