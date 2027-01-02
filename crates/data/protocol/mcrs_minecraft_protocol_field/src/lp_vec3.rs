use derive_more::{From, Into};
use glam::DVec3;

use mcrs_minecraft_wire::Sink;
use mcrs_minecraft_wire::{Decode, Encode, Result, VarInt};

#[derive(Copy, Clone, PartialEq, Default, Debug, From, Into)]
pub struct LpVec3(pub DVec3);

impl LpVec3 {
    const LEGACY_MAX: f64 = 3.9;
    const LEGACY_UNITS_PER_BLOCK: f64 = 8000.0;

    #[must_use]
    pub fn legacy_velocity(self) -> [i16; 3] {
        let scaled = |value: f64| {
            (value.clamp(-Self::LEGACY_MAX, Self::LEGACY_MAX) * Self::LEGACY_UNITS_PER_BLOCK) as i16
        };
        [scaled(self.0.x), scaled(self.0.y), scaled(self.0.z)]
    }
}

impl LpVec3 {
    pub const ABS_MAX_VALUE: f64 = 1.7179869183E10;
    pub const ABS_MIN_VALUE: f64 = 3.051944088384301E-5;

    #[must_use]
    pub fn rounded(self) -> Self {
        let values = self.0.to_array().map(sanitize);
        let Some(scale) = scale_of(values) else {
            return Self(DVec3::ZERO);
        };
        let scale = scale as f64;
        Self(DVec3::from_array(
            values.map(|value| unpack(pack(value / scale)) * scale),
        ))
    }
}

const MAX_QUANTIZED_VALUE: f64 = 32766.0;
const DATA_BITS_MASK: u64 = 32767;
const CONTINUATION_FLAG: u64 = 4;
const X_OFFSET: u32 = 3;
const Y_OFFSET: u32 = 18;
const Z_OFFSET: u32 = 33;

fn sanitize(value: f64) -> f64 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(-LpVec3::ABS_MAX_VALUE, LpVec3::ABS_MAX_VALUE)
    }
}

fn scale_of([x, y, z]: [f64; 3]) -> Option<u64> {
    let longest = x.abs().max(y.abs()).max(z.abs());
    (longest >= LpVec3::ABS_MIN_VALUE).then(|| longest.ceil() as u64)
}

fn pack(value: f64) -> u64 {
    ((value * 0.5 + 0.5) * MAX_QUANTIZED_VALUE).round() as u64
}

fn unpack(value: u64) -> f64 {
    ((value & DATA_BITS_MASK) as f64).min(MAX_QUANTIZED_VALUE) * 2.0 / MAX_QUANTIZED_VALUE - 1.0
}

impl Encode for LpVec3 {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        let [x, y, z] = self.0.to_array().map(sanitize);
        let Some(scale) = scale_of([x, y, z]) else {
            return 0u8.encode(out);
        };
        let is_partial = scale & 3 != scale;
        let markers = if is_partial {
            scale & 3 | CONTINUATION_FLAG
        } else {
            scale
        };
        let divisor = scale as f64;
        let buffer = markers
            | pack(x / divisor) << X_OFFSET
            | pack(y / divisor) << Y_OFFSET
            | pack(z / divisor) << Z_OFFSET;

        (buffer as u8).encode(out)?;
        ((buffer >> 8) as u8).encode(out)?;
        ((buffer >> 16) as u32).encode(out)?;
        if is_partial {
            VarInt((scale >> 2) as i32).encode(out)?;
        }
        Ok(())
    }
}

impl Decode<'_> for LpVec3 {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let lowest = u64::from(u8::decode(r)?);
        if lowest == 0 {
            return Ok(Self(DVec3::ZERO));
        }

        let middle = u64::from(u8::decode(r)?);
        let highest = u64::from(u32::decode(r)?);
        let buffer = highest << 16 | middle << 8 | lowest;

        let mut scale = lowest & 3;
        if lowest & CONTINUATION_FLAG == CONTINUATION_FLAG {
            scale |= u64::from(VarInt::decode(r)?.0 as u32) << 2;
        }
        let scale = scale as f64;

        Ok(Self(DVec3::new(
            unpack(buffer >> X_OFFSET) * scale,
            unpack(buffer >> Y_OFFSET) * scale,
            unpack(buffer >> Z_OFFSET) * scale,
        )))
    }
}
