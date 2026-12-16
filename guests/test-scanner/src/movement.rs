use super::{Scanner, guest};
use guest::{
    property_actions::{self, Grant, PropertyEdit, Replacement},
    relocation::{self, Boundary, Receipt, Selection},
    semantic_move::{self, Document, Fact, PathSyntax, Plan, Query, QueryKind, Request},
    tags,
};

#[cfg(target_arch = "wasm32")]
guest::relocation::export!(Scanner with_types_in guest::relocation);
#[cfg(target_arch = "wasm32")]
guest::semantic_move::export!(Scanner with_types_in guest::semantic_move);
#[cfg(target_arch = "wasm32")]
guest::tags::export!(Scanner with_types_in guest::tags);

#[cfg(target_arch = "wasm32")]
guest::property_actions::export!(Scanner with_types_in guest::property_actions);

impl property_actions::Guest for Scanner {
    fn grants() -> Vec<Grant> {
        vec![]
    }
    fn creation_constraint(_: String, _: String) -> Option<String> {
        None
    }
    fn edits(source: Vec<u8>, owner: u32) -> Result<Vec<PropertyEdit>, String> {
        if owner != 0 || !source.starts_with(b"item") {
            return Ok(vec![]);
        }
        Ok(vec![PropertyEdit {
            target_type: "probe.text".into(),
            property: "system.root.name".into(),
            start: 0,
            end: 4,
            constraint: "Item name".into(),
        }])
    }
    fn prepare(_: Vec<u8>, _: u32, _: String, _: String) -> Result<Replacement, String> {
        Err("Read-only name".into())
    }
}
impl tags::Guest for Scanner {
    fn declarations() -> Vec<tags::Declaration> {
        vec![tags::declaration("text", &[])]
    }
    fn values(_: Vec<u8>) -> Result<Vec<tags::Group>, String> {
        Ok(vec![])
    }
}
impl relocation::Guest for Scanner {
    fn receipts() -> Vec<Receipt> {
        vec![Receipt {
            parent: "file".into(),
            children: vec!["text".into()],
        }]
    }
    fn select(source: Vec<u8>, node: u32) -> Result<Option<Selection>, String> {
        let plain = source.starts_with(b"plain");
        Ok((node == 0 && !source.is_empty()).then(|| Selection {
            start: 0,
            end: source.len() as u32,
            structural: plain,
            semantic: (!plain).then(|| "move".into()),
        }))
    }
    fn insert(
        source: Vec<u8>,
        parent: Option<u32>,
        _: Vec<u8>,
    ) -> Result<Option<Boundary>, String> {
        Ok((parent.is_none() && source.is_empty()).then(|| Boundary {
            offset: 0,
            prefix: String::new(),
            suffix: String::new(),
        }))
    }
}
impl semantic_move::Guest for Scanner {
    fn eligible(_: Vec<Document>, movements: Vec<Request>) -> Result<Vec<bool>, String> {
        Ok(movements
            .iter()
            .map(|m| m.destination.file != "blocked.probe")
            .collect())
    }
    fn queries(files: Vec<Document>, request: Request) -> Result<Vec<Query>, String> {
        let mut site = request.selected;
        if files
            .iter()
            .any(|doc| doc.file == site.file && doc.text == "item local")
        {
            site.start += 5;
        } else {
            site.end = site.start + 4;
        }
        Ok(vec![Query {
            kind: QueryKind::References,
            site,
        }])
    }
    fn prepare(files: Vec<Document>, request: Request, facts: Vec<Fact>) -> Result<Plan, String> {
        if facts.len() != 1 || facts[0].locations.is_empty() {
            return Err("Missing binding".into());
        }
        if files
            .iter()
            .any(|doc| doc.file == request.selected.file && doc.text == "item allowed")
        {
            return Ok(Plan {
                syntax: PathSyntax {
                    separator: ".".into(),
                    escape: String::new(),
                    import_keyword: "using".into(),
                    anonymous_alias: String::new(),
                },
                changes: vec![],
                warnings: vec![],
            });
        }
        Err("The receiving scope cannot access the private dependency".into())
    }
}
