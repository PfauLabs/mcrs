use std::borrow::Cow;
use std::io::Write;

use mcrs_minecraft_wire::Bounded;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::Result;
use mcrs_minecraft_wire::VarInt;
use mcrs_minecraft_wire::utf16_byte_offset;
use mcrs_minecraft_wire::utf16_len;

const MAX_NAME: usize = 255;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Debug, Default, PartialEq, Eq, Encode, Decode)]
pub struct DebugGoals(pub Vec<DebugGoal>);

#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode)]
pub struct DebugGoal {
    pub priority: VarInt,
    pub running: bool,
    pub name: GoalName,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoalName(Cow<'static, str>);

impl From<&'static str> for GoalName {
    fn from(name: &'static str) -> Self {
        Self(Cow::Borrowed(name.get(..kept_bytes(name)).unwrap_or(name)))
    }
}

fn kept_bytes(name: &str) -> usize {
    let end = utf16_byte_offset(name, MAX_NAME);
    match name.get(..end) {
        Some(kept) if utf16_len(kept) > MAX_NAME => {
            kept.char_indices().next_back().map_or(0, |(at, _)| at)
        }
        _ => end,
    }
}

impl Encode for GoalName {
    fn encode(&self, w: impl Write) -> Result<()> {
        Bounded::<&str, MAX_NAME>(&self.0).encode(w)
    }
}

impl Decode<'_> for GoalName {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let name = Bounded::<String, MAX_NAME>::decode(r)?;
        Ok(Self(Cow::Owned(name.0)))
    }
}
