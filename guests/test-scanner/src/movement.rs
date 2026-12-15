use super::{Scanner, guest};
use guest::{
    relocation::{self, Boundary, Receipt, Selection},
    semantic_move::{self, Document, Fact, Plan, Query, QueryKind, Request},
    tags,
};

#[cfg(target_arch = "wasm32")]
guest::relocation::export!(Scanner with_types_in guest::relocation);
#[cfg(target_arch = "wasm32")]
guest::semantic_move::export!(Scanner with_types_in guest::semantic_move);
#[cfg(target_arch = "wasm32")]
guest::tags::export!(Scanner with_types_in guest::tags);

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
    fn queries(_: Vec<Document>, request: Request) -> Result<Vec<Query>, String> {
        let mut site = request.selected;
        site.end = site.start + 4;
        Ok(vec![Query {
            kind: QueryKind::References,
            site,
        }])
    }
    fn prepare(_: Vec<Document>, _: Request, facts: Vec<Fact>) -> Result<Plan, String> {
        if facts.len() != 1 || facts[0].locations.is_empty() {
            return Err("Missing binding".into());
        }
        Err("The receiving scope cannot access the private dependency".into())
    }
}
