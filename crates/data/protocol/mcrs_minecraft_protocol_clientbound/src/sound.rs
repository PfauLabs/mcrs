use std::io::Write;

use glam::DVec3;
use mcrs_minecraft_protocol::{Decode, Encode, Result, VarInt};
use mcrs_minecraft_resource::ResourceLocationBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum SoundHolder {
    Registry(u16),
    Direct {
        location: ResourceLocationBuf,
        fixed_range: Option<f32>,
    },
}

impl SoundHolder {
    #[must_use]
    pub const fn registry(id: u16) -> Self {
        Self::Registry(id)
    }

    #[must_use]
    pub const fn direct(location: ResourceLocationBuf, fixed_range: Option<f32>) -> Self {
        Self::Direct {
            location,
            fixed_range,
        }
    }
}

impl Encode for SoundHolder {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        match self {
            Self::Registry(id) => VarInt(i32::from(*id) + 1).encode(w),
            Self::Direct {
                location,
                fixed_range,
            } => {
                VarInt(0).encode(&mut w)?;
                location.encode(&mut w)?;
                fixed_range.encode(w)
            }
        }
    }
}

impl Decode<'_> for SoundHolder {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let VarInt(raw) = VarInt::decode(r)?;
        if raw == 0 {
            let location = ResourceLocationBuf::decode(r)?;
            let fixed_range = Option::<f32>::decode(r)?;
            return Ok(Self::Direct {
                location,
                fixed_range,
            });
        }
        let Some(id) = raw
            .checked_sub(1)
            .and_then(|value| u16::try_from(value).ok())
        else {
            return Err(mcrs_minecraft_protocol::wire::ErrorKind::UnknownTag {
                ty: "SoundHolder",
                tag: raw,
            }
            .into());
        };
        Ok(Self::Registry(id))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SoundSource {
    Master = 0,
    Music = 1,
    Records = 2,
    Weather = 3,
    Blocks = 4,
    Hostile = 5,
    Neutral = 6,
    Players = 7,
    Ambient = 8,
    Voice = 9,
    Ui = 10,
}

impl Encode for SoundSource {
    fn encode(&self, w: impl Write) -> Result<()> {
        VarInt(i32::from(*self as u8)).encode(w)
    }
}

impl Decode<'_> for SoundSource {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        match VarInt::decode(r)?.0 {
            0 => Ok(Self::Master),
            1 => Ok(Self::Music),
            2 => Ok(Self::Records),
            3 => Ok(Self::Weather),
            4 => Ok(Self::Blocks),
            5 => Ok(Self::Hostile),
            6 => Ok(Self::Neutral),
            7 => Ok(Self::Players),
            8 => Ok(Self::Ambient),
            9 => Ok(Self::Voice),
            10 => Ok(Self::Ui),
            tag => Err(mcrs_minecraft_protocol::wire::ErrorKind::UnknownTag {
                ty: "SoundSource",
                tag,
            }
            .into()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundSound {
    pub sound: SoundHolder,
    pub source: SoundSource,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub volume: f32,
    pub pitch: f32,
    pub seed: i64,
}

impl ClientboundSound {
    #[must_use]
    pub fn position(&self) -> DVec3 {
        DVec3::new(
            f64::from(self.x) / 8.0,
            f64::from(self.y) / 8.0,
            f64::from(self.z) / 8.0,
        )
    }

    #[must_use]
    pub fn fixed_point(pos: DVec3) -> (i32, i32, i32) {
        fn scale(coord: f64) -> i32 {
            if !coord.is_finite() {
                return 0;
            }
            (coord * 8.0).clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
        }
        (scale(pos.x), scale(pos.y), scale(pos.z))
    }
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundSoundEntity {
    pub sound: SoundHolder,
    pub source: SoundSource,
    pub entity_id: VarInt,
    pub volume: f32,
    pub pitch: f32,
    pub seed: i64,
}
