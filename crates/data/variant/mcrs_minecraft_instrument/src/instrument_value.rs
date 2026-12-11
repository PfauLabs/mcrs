use std::io::Write;

use mcrs_minecraft_codec::{NonNegativeFloat, NonNegativeInt, PositiveFloat, is_default};
use mcrs_minecraft_item::Text;
use mcrs_minecraft_registries::{FromWire, Refs, Resolved, Wire, registry_value};
use mcrs_minecraft_resource::RegistryValue;
use mcrs_minecraft_sound::Sound;
use mcrs_minecraft_wire::{Decode, Encode, Result, VarInt};
use serde::{Deserialize, Serialize};

#[registry_value]
#[derive(FromWire, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstrumentValue<M: Refs = Resolved> {
    pub sound_event: Sound<M>,
    pub use_duration: NonNegativeFloat,
    pub range: PositiveFloat,
    #[serde(default, skip_serializing_if = "is_default")]
    pub durability_damage: NonNegativeInt,
    pub description: Text<M::Nbt>,
}

impl RegistryValue for InstrumentValue {
    type Registry = mcrs_minecraft_item_component_key::registry_keys::InstrumentValue;
}

impl Encode for InstrumentValue<Wire> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.sound_event.encode(&mut w)?;
        self.use_duration.0.encode(&mut w)?;
        self.range.0.encode(&mut w)?;
        VarInt(self.durability_damage.0).encode(&mut w)?;
        self.description.encode(w)
    }
}

impl Decode<'_> for InstrumentValue<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(InstrumentValue {
            sound_event: Decode::decode(r)?,
            use_duration: NonNegativeFloat(f32::decode(r)?),
            range: PositiveFloat(f32::decode(r)?),
            durability_damage: mcrs_minecraft_codec::Bounded(VarInt::decode(r)?.0),
            description: Decode::decode(r)?,
        })
    }
}
