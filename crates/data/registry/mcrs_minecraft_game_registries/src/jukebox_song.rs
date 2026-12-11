use std::io::Write;

use mcrs_minecraft_codec::{Bounded, PositiveFloat};
use mcrs_minecraft_item::Text;
use mcrs_minecraft_registries::{FromWire, Refs, Resolved, Wire, registry_value};
use mcrs_minecraft_resource::RegistryValue;
use mcrs_minecraft_sound::Sound;
use mcrs_minecraft_wire::{Decode, Encode, Result, VarInt};
use serde::{Deserialize, Serialize};

#[registry_value]
#[derive(FromWire, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JukeboxSong<M: Refs = Resolved> {
    pub sound_event: Sound<M>,
    pub description: Text<M::Nbt>,
    pub length_in_seconds: PositiveFloat,
    pub comparator_output: Bounded<0, 15>,
}

impl RegistryValue for JukeboxSong {
    type Registry = mcrs_minecraft_item_component_key::registry_keys::JukeboxSong;
}

impl Encode for JukeboxSong<Wire> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.sound_event.encode(&mut w)?;
        self.description.encode(&mut w)?;
        self.length_in_seconds.0.encode(&mut w)?;
        VarInt(self.comparator_output.0).encode(w)
    }
}

impl Decode<'_> for JukeboxSong<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(JukeboxSong {
            sound_event: Decode::decode(r)?,
            description: Decode::decode(r)?,
            length_in_seconds: PositiveFloat(f32::decode(r)?),
            comparator_output: Bounded(VarInt::decode(r)?.0),
        })
    }
}
