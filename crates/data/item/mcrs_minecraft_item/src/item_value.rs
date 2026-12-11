use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_registries::{Named, Refs, Resolve, Resolved, Wire};
use mcrs_minecraft_text::{TextSerde, TextTypes};
use mcrs_minecraft_wire::{Decode, Encode, Result};
use serde::{Deserialize, Serialize};
use std::io::Write;

use crate::dialog::DialogRef;
use crate::resolved_item::ResolvedItem;

#[derive(
    Clone, Debug, PartialEq, Resolve, mcrs_minecraft_registries::FromWire, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct ItemValue<M: Refs = Resolved>(pub M::Value<ResolvedItem>);

impl<M: Refs> TextTypes for ItemValue<M> {
    type EntityKey = M::Id<EntityType>;
    type Dialog = DialogRef<M>;
}

impl TextSerde for ItemValue<Named> {}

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
