use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_core::codec::int_value;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use serde::{Deserialize, Serialize};

use crate::component::common::TypedEntityData;
use mcrs_minecraft_wire::{Decode, Encode, Result, VarInt};
use std::io::Write;

macro_rules! typed_entity_component {
    ($($ty:ident($registry:ident)),* $(,)?) => {$(
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[derive(mcrs_minecraft_wire::Encode, mcrs_minecraft_wire::Decode)]
        #[serde(transparent)]
        pub struct $ty(pub TypedEntityData<$registry>);
    )*};
}

typed_entity_component! {
    EntityData(EntityType),
    BlockEntityData(BlockEntityType),
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize, Encode, Decode)]
#[serde(transparent)]
pub struct Bees(pub Vec<BeeOccupant>);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BeeOccupant {
    pub entity_data: TypedEntityData<EntityType>,
    #[serde(deserialize_with = "int_value")]
    pub ticks_in_hive: i32,
    #[serde(deserialize_with = "int_value")]
    pub min_ticks_in_hive: i32,
}

impl Encode for BeeOccupant {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.entity_data.encode(&mut w)?;
        VarInt(self.ticks_in_hive).encode(&mut w)?;
        VarInt(self.min_ticks_in_hive).encode(w)
    }
}

impl Decode<'_> for BeeOccupant {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(BeeOccupant {
            entity_data: TypedEntityData::decode(r)?,
            ticks_in_hive: VarInt::decode(r)?.0,
            min_ticks_in_hive: VarInt::decode(r)?.0,
        })
    }
}
