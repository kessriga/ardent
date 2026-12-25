//! CEL asks for a binding when execution reaches it. Aliases borrow the same value.
use super::{Input, MapInputs, MapReads, node::Node};
use crate::bindings::ardent::computed::{
    functions,
    types::{MapKind, MapRequest},
};
use crate::entities::Catalog;
use cel::ExecutionError;
use cel::common::types::{CelList, CelString};
use cel::common::value::CowVal;
use cel::context::VariableResolver;
use std::sync::{Arc, OnceLock};

pub(crate) struct Environment<'a> {
    catalog: &'a Catalog,
    pub(crate) inputs: Arc<MapInputs>,
    index: Option<u32>,
    node: OnceLock<Option<Input>>,
    children: OnceLock<Option<Input>>,
    descendants: OnceLock<Option<Input>>,
}

impl<'a> Environment<'a> {
    pub(crate) fn new(catalog: &'a Catalog, maps: &'a Arc<MapReads>, index: Option<u32>) -> Self {
        Self {
            catalog,
            inputs: Arc::new(MapInputs::new(maps)),
            index,
            node: OnceLock::new(),
            children: OnceLock::new(),
            descendants: OnceLock::new(),
        }
    }

    fn fetch(&self, index: u32, name: &str) -> Result<Input, ExecutionError> {
        if name == "node" {
            return Ok(Box::new(Node::receiver(index, &self.inputs)));
        }
        let json = functions::read_map(index, MapKind::Outline, &MapRequest::Key(name.into()))
            .map_err(|reason| ExecutionError::function_error(name, reason))?;
        let indices: Vec<u32> = serde_json::from_str(&json)
            .map_err(|e| ExecutionError::function_error(name, e.to_string()))?;
        let nodes: Vec<Input> = indices
            .into_iter()
            .map(|index| {
                let node = if name == "children" {
                    Node::child(index, &self.inputs)
                } else {
                    Node::receiver(index, &self.inputs)
                };
                Box::new(node) as Input
            })
            .collect();
        Ok(Box::new(CelList::from(nodes)))
    }
}

impl VariableResolver for Environment<'_> {
    fn resolve<'b>(&'b self, name: &str) -> Option<CowVal<'b, 'b>> {
        let (key, slot) = match name {
            "node" | "entity" => ("node", &self.node),
            "children" => ("children", &self.children),
            "descendants" => ("descendants", &self.descendants),
            _ => {
                return self
                    .catalog
                    .is_symbol(name)
                    .then(|| CowVal::owned(CelString::from(name.to_owned())));
            }
        };
        let index = self.index?;
        slot.get_or_init(|| match self.fetch(index, key) {
            Ok(value) => Some(value),
            Err(error) => {
                self.inputs.maps.failure.get_or_init(|| error);
                None
            }
        })
        .as_deref()
        .map(CowVal::Borrowed)
    }
}
