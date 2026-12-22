use bitfield_struct::bitfield;
use mcrs_minecraft_protocol::{Decode, Encode, Result};
use mcrs_minecraft_text::RawText;

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub enum BossBarOperation<'a> {
    Add {
        name: RawText<'a>,
        progress: f32,
        color: BossBarColor,
        style: BossBarStyle,
        flags: BossBarFlags,
    },
    Remove,
    UpdateProgress(f32),
    UpdateName(RawText<'a>),
    UpdateStyle {
        color: BossBarColor,
        style: BossBarStyle,
    },
    UpdateFlags(BossBarFlags),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Encode, Decode)]
pub enum BossBarColor {
    Pink,
    Blue,
    Red,
    Green,
    Yellow,
    Purple,
    White,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Encode, Decode)]
pub enum BossBarStyle {
    Progress,
    Notched6,
    Notched10,
    Notched12,
    Notched20,
}

#[bitfield(u8)]
#[derive(PartialEq, Eq, Encode)]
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
