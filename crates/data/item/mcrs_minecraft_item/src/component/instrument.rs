use mcrs_minecraft_codec::{NonNegativeInt, is_default};
use mcrs_minecraft_registries::{Ref, Refs, Resolved, registry_value};
use mcrs_minecraft_resource::RegistryValue;
use serde::{Deserialize, Serialize};

use crate::Text;
use crate::component::common::WireRef;
use crate::component::consume::non_negative_float;
use crate::dialog::positive_float;
use mcrs_minecraft_registries::Wire;
use mcrs_minecraft_sound::Sound;
use mcrs_minecraft_wire::{Decode, Encode, Result, VarInt};
use std::io::Write;

#[registry_value]
#[derive(mcrs_minecraft_registries::FromWire, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstrumentValue<M: Refs = Resolved> {
    pub sound_event: Sound<M>,
    #[serde(deserialize_with = "non_negative_float")]
    pub use_duration: f32,
    #[serde(deserialize_with = "positive_float")]
    pub range: f32,
    #[serde(default, skip_serializing_if = "is_default")]
    pub durability_damage: NonNegativeInt,
    pub description: Text<M::Nbt>,
}

impl RegistryValue for InstrumentValue {
    type Registry = mcrs_minecraft_item_component_key::registry_keys::InstrumentValue;
}

#[registry_value]
#[derive(
    mcrs_minecraft_registries::FromWire,
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    Encode,
    Decode,
)]
#[serde(transparent)]
pub struct Instrument<M: Refs = Resolved>(
    pub  Ref<
        M,
        mcrs_minecraft_item_component_key::registry_keys::InstrumentValue,
        InstrumentValue<M>,
    >,
);

#[registry_value]
#[derive(mcrs_minecraft_registries::FromWire, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JukeboxSong<M: Refs = Resolved> {
    pub sound_event: Sound<M>,
    pub description: Text<M::Nbt>,
    #[serde(deserialize_with = "positive_float")]
    pub length_in_seconds: f32,
    pub comparator_output: mcrs_minecraft_codec::Bounded<0, 15>,
}

impl RegistryValue for JukeboxSong {
    type Registry = mcrs_minecraft_item_component_key::registry_keys::JukeboxSong;
}

#[registry_value]
#[derive(
    mcrs_minecraft_registries::FromWire,
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    Encode,
    Decode,
)]
#[serde(transparent)]
pub struct JukeboxPlayable<M: Refs = Resolved>(
    pub WireRef<M, mcrs_minecraft_item_component_key::registry_keys::JukeboxSong, JukeboxSong<M>>,
);

impl Encode for InstrumentValue<Wire> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.sound_event.encode(&mut w)?;
        self.use_duration.encode(&mut w)?;
        self.range.encode(&mut w)?;
        VarInt(self.durability_damage.0).encode(&mut w)?;
        self.description.encode(w)
    }
}

impl Decode<'_> for InstrumentValue<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(InstrumentValue {
            sound_event: Decode::decode(r)?,
            use_duration: f32::decode(r)?,
            range: f32::decode(r)?,
            durability_damage: mcrs_minecraft_codec::Bounded(VarInt::decode(r)?.0),
            description: Decode::decode(r)?,
        })
    }
}

impl Encode for JukeboxSong<Wire> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.sound_event.encode(&mut w)?;
        self.description.encode(&mut w)?;
        self.length_in_seconds.encode(&mut w)?;
        VarInt(self.comparator_output.0).encode(w)
    }
}

impl Decode<'_> for JukeboxSong<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(JukeboxSong {
            sound_event: Decode::decode(r)?,
            description: Decode::decode(r)?,
            length_in_seconds: f32::decode(r)?,
            comparator_output: mcrs_minecraft_codec::Bounded(VarInt::decode(r)?.0),
        })
    }
}
