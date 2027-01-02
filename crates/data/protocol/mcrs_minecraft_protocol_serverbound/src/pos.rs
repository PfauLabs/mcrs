use bitfield_struct::bitfield;
use derive_more::Deref;
use glam::DVec3;
use mcrs_minecraft_wire::Sink;
use mcrs_minecraft_wire::{Decode, Encode, Result};
use mcrs_voxel::ColumnPos;

#[derive(Clone, Copy, PartialEq, Debug, Default, Deref)]
pub struct Position(DVec3);

impl Position {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self(DVec3::new(x, y, z))
    }
}

impl From<DVec3> for Position {
    fn from(value: DVec3) -> Self {
        Position(value)
    }
}

impl From<Position> for DVec3 {
    fn from(value: Position) -> Self {
        value.0
    }
}

impl Encode for Position {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        let pos = self.0;
        pos.encode(out)?;
        Ok(())
    }
}

impl Decode<'_> for Position {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let pos = DVec3::decode(r)?;
        Ok(Position(pos))
    }
}

#[bitfield(u8)]
#[derive(PartialEq, Eq)]
pub struct MoveFlags {
    pub on_ground: bool,
    pub horizontal_collision: bool,
    #[bits(6)]
    _pad: u8,
}

impl Encode for MoveFlags {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        self.0.encode(out)?;
        Ok(())
    }
}

impl Decode<'_> for MoveFlags {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let byte = u8::decode(r)?;
        Ok(MoveFlags::from_bits(byte))
    }
}

impl From<Position> for ColumnPos {
    #[inline]
    fn from(pos: Position) -> Self {
        Self::from(*pos)
    }
}
