use bitfield_struct::bitfield;
use mcrs_minecraft_wire::{Decode, Encode, Result};

#[bitfield(u8)]
#[derive(PartialEq, Eq, Encode)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct BossBarFlags {
    pub darken_sky: bool,
    pub play_boss_music: bool,
    pub dense_fog: bool,
    #[bits(5)]
    __: u8,
}

impl Decode<'_> for BossBarFlags {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let sent = Self::from_bits(u8::decode(r)?);
        Ok(Self::new()
            .with_darken_sky(sent.darken_sky())
            .with_play_boss_music(sent.play_boss_music())
            .with_dense_fog(sent.dense_fog()))
    }
}
