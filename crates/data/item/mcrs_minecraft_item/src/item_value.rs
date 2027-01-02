use mcrs_minecraft_registries::{Named, Refs, Resolve, Resolved, Wire};
use mcrs_minecraft_text::{ItemHover, TextMap};
use mcrs_minecraft_wire::{Decode, Encode, Result, Sink};
use serde::{Deserialize, Deserializer, Serialize, de};

use crate::dialog::DialogRef;
use crate::item_hover_map::ItemHoverMap;
use crate::resolved_item::ResolvedItem;

#[derive(
    Clone, Debug, PartialEq, Resolve, mcrs_minecraft_registries::FromWire, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct ItemValue<M: Refs = Resolved>(pub(crate) M::Value<ResolvedItem>);

impl Encode for ItemValue<Wire> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        self.0.encode(out)
    }
}

impl Decode<'_> for ItemValue<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Decode::decode(r).map(Self)
    }
}

impl<M: Refs> mcrs_minecraft_text::TextTypes for ItemValue<M> {
    type EntityKey = M::Id<mcrs_minecraft_entity_type_key::entity_type_keys::EntityType>;
    type Dialog = DialogRef<M>;
}

impl mcrs_minecraft_text::TextSerde for ItemValue<Named> {
    fn hover_item<'de, D: Deserializer<'de>>(d: D) -> core::result::Result<Self, D::Error> {
        let hover = ItemHover::deserialize(d)?;
        ItemHoverMap.item(&hover).map_err(de::Error::custom)
    }
}

pub type Text<M = Resolved> = mcrs_minecraft_text::Text<ItemValue<M>>;
