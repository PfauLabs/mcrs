use mcrs_minecraft_registries::{Named, Refs, Resolve, Resolved, Wire};
use mcrs_minecraft_text::{ItemHover, TextMap};
use mcrs_minecraft_wire::{Decode, Encode, Result};
use serde::{Deserialize, Deserializer, Serialize, de};
use std::io::Write;

use crate::item_hover_map::ItemHoverMap;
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

impl mcrs_minecraft_text::TextSerde for ItemValue<Named> {
    fn hover_item<'de, D: Deserializer<'de>>(d: D) -> core::result::Result<Self, D::Error> {
        let hover = ItemHover::deserialize(d)?;
        ItemHoverMap.item(&hover).map_err(de::Error::custom)
    }
}

pub type Text<M = Resolved> = mcrs_minecraft_text::Text<ItemValue<M>>;
