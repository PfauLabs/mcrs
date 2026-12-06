use std::io::Write;

use mcrs_minecraft_wire::{Context, Decode, Encode, ErrorKind, Result, VarInt};

use crate::{BlockStateNumber, Direction};

impl Encode for BlockStateNumber {
    fn encode(&self, w: impl Write) -> Result<()> {
        VarInt(i32::from(self.0)).encode(w)
    }
}

impl Decode<'_> for BlockStateNumber {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let VarInt(raw) = VarInt::decode(r)?;
        u16::try_from(raw)
            .map(BlockStateNumber)
            .ok()
            .with_context(|| format!("block state {raw} is outside 0..=65535"))
    }
}

impl Encode for Direction {
    fn encode(&self, w: impl Write) -> Result<()> {
        VarInt(self.id() as i32).encode(w)
    }
}

impl Decode<'_> for Direction {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(match VarInt::decode(r)?.0 {
            0 => Direction::Down,
            1 => Direction::Up,
            2 => Direction::North,
            3 => Direction::South,
            4 => Direction::West,
            5 => Direction::East,
            tag => {
                let ty = "Direction";
                return Err(ErrorKind::UnknownTag { ty, tag }.into());
            }
        })
    }
}
