use mcrs_minecraft_registries::{Refs, Resolve, Resolved, Wire};
use mcrs_minecraft_wire::{Decode, Encode, Result};
use serde::{Deserialize, Serialize};
use std::io::Write;

use crate::resolved_item::ResolvedItem;

#[derive(
    Clone, Debug, PartialEq, Resolve, mcrs_minecraft_registries::FromWire, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct ItemValue<M: Refs = Resolved>(pub M::Value<ResolvedItem>);

impl Encode for ItemValue<Wire> {
    fn encode(&self, w: impl Write) -> Result<()> {
        self.0.encode(w)
    }
}

impl Decode<'_> for ItemValue<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Decode::decode(r).map(Self)
    }
}

pub type Text<M = Resolved> = mcrs_minecraft_text::Text<ItemValue<M>>;
