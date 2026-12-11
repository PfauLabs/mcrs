use std::io::Write;

use mcrs_minecraft_wire::{Decode, Encode, Result, VarInt};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwingAnimationKind {
    None,
    Whack,
    Stab,
}

impl SwingAnimationKind {
    pub const ALL: [Self; 3] = [Self::None, Self::Whack, Self::Stab];
}

impl Encode for SwingAnimationKind {
    fn encode(&self, w: impl Write) -> Result<()> {
        VarInt(*self as i32).encode(w)
    }
}

impl Decode<'_> for SwingAnimationKind {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let id = VarInt::decode(r)?.0;
        Ok(usize::try_from(id)
            .ok()
            .and_then(|id| Self::ALL.get(id).copied())
            .unwrap_or(Self::None))
    }
}
