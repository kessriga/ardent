//! Project data exposed through the stored view host imports.

use std::collections::{BTreeMap, HashMap};
use std::mem;
use std::sync::Arc;

use ardent_core::outline::{self, Outline};
use wasmtime::component::Linker;
use wasmtime::{Error, StoreContextMut};

use super::ardent::plugin::types::{Node, Outline as GuestOutline, Span};
use crate::runtime::{HostState, MEMORY_BYTES};

pub use super::ardent::plugin::types::Backlink;

/// A snapshot of current tracked outlines and incoming references from stored view entries.
#[derive(Default)]
pub struct ViewHost {
    pub outlines: Arc<BTreeMap<String, Outline>>,
    pub backlinks: BTreeMap<String, Vec<Backlink>>,
}

pub(super) fn link(linker: &mut Linker<HostState>) -> wasmtime::Result<()> {
    let mut api = linker.instance("ardent:plugin/host@0.1.0")?;
    api.func_wrap("outline-of", outline_of)?;
    api.func_wrap("backlinks", backlinks)
}

fn outline_of(
    mut store: StoreContextMut<'_, HostState>,
    (file,): (String,),
) -> wasmtime::Result<(Option<GuestOutline>,)> {
    let host = Arc::clone(&store.data().view);
    let Some(outline) = host.outlines.get(&file) else {
        return Ok((None,));
    };
    charge(
        &mut store,
        outline
            .nodes
            .iter()
            .map(|n| mem::size_of::<Node>() + n.path.len() + n.kind.len() + n.label.len())
            .chain([file.len()]),
    )?;
    let mut indices = HashMap::new();
    let mut nodes = Vec::with_capacity(outline.nodes.len());
    for (index, n) in outline.nodes.iter().enumerate() {
        let parent = outline::parent_path(&n.path)
            .map(|p| {
                indices
                    .get(p)
                    .copied()
                    .ok_or_else(|| Error::msg("invalid outline parent"))
            })
            .transpose()?;
        indices.insert(n.path.as_str(), u32::try_from(index)?);
        nodes.push(Node {
            path: n.path.clone(),
            kind: n.kind.clone(),
            label: n.label.clone(),
            range: Span {
                start: u32::try_from(n.range.start)?,
                end: u32::try_from(n.range.end)?,
            },
            parent,
        });
    }
    Ok((Some(GuestOutline { file, nodes }),))
}

fn backlinks(
    mut store: StoreContextMut<'_, HostState>,
    (target,): (String,),
) -> wasmtime::Result<(Vec<Backlink>,)> {
    let host = Arc::clone(&store.data().view);
    let links = host
        .backlinks
        .get(&target)
        .map(Vec::as_slice)
        .unwrap_or_default();
    charge(
        &mut store,
        links
            .iter()
            .map(|b| mem::size_of::<Backlink>() + b.view.len() + b.anchor.len() + b.summary.len())
            .chain([mem::size_of::<String>() + target.len()]),
    )?;
    store.data_mut().backlink_reads.insert(target);
    Ok((links.to_vec(),))
}

// Bound the host copy before allocating it and charge repeated queries against the calling guest's fuel.
fn charge(
    store: &mut StoreContextMut<'_, HostState>,
    mut items: impl Iterator<Item = usize>,
) -> wasmtime::Result<()> {
    let remaining = items
        .try_fold(MEMORY_BYTES, |left, bytes| left.checked_sub(bytes))
        .ok_or_else(|| Error::msg("project query exceeds the transfer limit"))?;
    let fuel = store
        .get_fuel()?
        .checked_sub((MEMORY_BYTES - remaining) as u64)
        .ok_or_else(|| Error::msg("project query exhausted fuel"))?;
    store.set_fuel(fuel)
}
