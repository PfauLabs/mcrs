use mcrs_minecraft_wire::{Context, Decode, Encode, Result, VarInt};
use mcrs_voxel::BlockStateId;
use std::io::Write;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BlockStateNumber(pub u16);

impl From<BlockStateId> for BlockStateNumber {
    fn from(id: BlockStateId) -> Self {
        Self(id.number())
    }
}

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
