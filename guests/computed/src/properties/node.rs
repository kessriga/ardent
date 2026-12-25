//! A node keeps its CEL struct type while fields and maps load on selection.
use super::{DeferredMap, MapInputs};
use crate::bindings::ardent::computed::types::MapKind;
use crate::entities;
use cel::ExecutionError;
use cel::common::traits::Indexer;
use cel::common::types::{CelString, CelStruct, Type};
use cel::common::value::{CowVal, Val};
use std::any::Any;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub(super) struct NodeIdentity {
    index: u32,
    inputs: Arc<MapInputs>,
}

impl PartialEq for NodeIdentity {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index && Arc::ptr_eq(&self.inputs, &other.inputs)
    }
}

impl NodeIdentity {
    fn new(index: u32, inputs: &Arc<MapInputs>) -> Self {
        Self {
            index,
            inputs: Arc::clone(inputs),
        }
    }

    fn map(&self, kind: MapKind) -> Result<DeferredMap, ExecutionError> {
        self.inputs.handle(self.index, kind)
    }
}

#[derive(Clone, Debug)]
pub(super) enum Node {
    Outline(NodeIdentity, MapKind),
    Supplied(Option<NodeIdentity>, Arc<CelStruct<'static>>),
}

impl Node {
    pub(super) fn receiver(index: u32, inputs: &Arc<MapInputs>) -> Self {
        Self::Outline(NodeIdentity::new(index, inputs), MapKind::Properties)
    }

    pub(super) fn child(index: u32, inputs: &Arc<MapInputs>) -> Self {
        Self::Outline(NodeIdentity::new(index, inputs), MapKind::ChildProperties)
    }

    pub(super) fn supplied(
        index: Option<u32>,
        inputs: &Arc<MapInputs>,
        fields: CelStruct<'static>,
    ) -> Self {
        Self::Supplied(
            index.map(|i| NodeIdentity::new(i, inputs)),
            Arc::new(fields),
        )
    }

    fn identity(&self) -> Option<&NodeIdentity> {
        match self {
            Self::Outline(id, _) => Some(id),
            Self::Supplied(id, _) => id.as_ref(),
        }
    }

    fn from_val(value: &dyn Val) -> Option<&Self> {
        value.as_any()?.downcast_ref()
    }

    pub(super) fn index(value: &dyn Val) -> Option<u32> {
        Some(Self::from_val(value)?.identity()?.index)
    }
}

impl Indexer for Node {
    fn get<'b, 'v>(&'b self, key: &dyn Val) -> Result<CowVal<'b, 'v>, ExecutionError>
    where
        Self: 'v,
    {
        let (id, properties) = match self {
            Self::Supplied(_, fields) => return fields.get(key),
            Self::Outline(id, properties) => (id, *properties),
        };
        match key.downcast_ref::<CelString>().map(CelString::inner) {
            Some("properties") => Ok(CowVal::owned(id.map(properties)?)),
            Some("views") => Ok(CowVal::owned(id.map(MapKind::Views)?)),
            _ => Box::new(id.map(MapKind::NodeFields)?)
                .steal(key)
                .map(CowVal::Owned),
        }
    }

    fn steal<'v>(self: Box<Self>, key: &dyn Val) -> Result<Box<dyn Val + 'v>, ExecutionError>
    where
        Self: 'v,
    {
        self.get(key).map(CowVal::into_owned)
    }
}

impl Val for Node {
    fn as_any(&self) -> Option<&dyn Any> {
        Some(self)
    }

    fn get_type(&self) -> &Type {
        Self::cel_type()
    }

    fn cel_type() -> &'static Type {
        static NODE: Type = Type::new_struct_type(entities::NODE);
        &NODE
    }

    fn as_indexer<'b, 'v>(&'b self) -> Option<&'b (dyn Indexer + 'v)>
    where
        Self: 'v,
    {
        Some(self)
    }

    fn equals(&self, other: &dyn Val) -> bool {
        let Some(other) = Self::from_val(other) else {
            return false;
        };
        match (self, other) {
            (Self::Supplied(None, a), Self::Supplied(None, b)) => Arc::ptr_eq(a, b),
            _ => self.identity() == other.identity(),
        }
    }

    fn clone_as_boxed<'v>(&self) -> Box<dyn Val + 'v>
    where
        Self: 'v,
    {
        Box::new(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::properties::MapReads;

    #[test]
    fn node_indices_are_local_to_one_evaluation() {
        let inputs = || {
            Arc::new(MapInputs::new(&Arc::new(MapReads {
                is_rule: true,
                failure: Default::default(),
                contribution: Default::default(),
            })))
        };
        let first = inputs();
        let node = Node::receiver(2, &first);
        assert!(node.equals(&Node::child(2, &first)));
        assert!(!node.equals(&Node::child(3, &first)));
        assert!(!node.equals(&Node::child(2, &inputs())));
    }
}
