use std::io::Write;

use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::Result;
use mcrs_minecraft_wire::bail;

use crate::DebugGoals;
use crate::DebugPath;
use crate::DebugType;
use crate::PathCountdown;

#[derive(Clone, Debug, PartialEq)]
pub enum DebugValue {
    Path(DebugPath),
    Goals(DebugGoals),
}

impl DebugValue {
    pub const KINDS: [DebugType; 2] = [DebugType::GoalSelectors, DebugType::EntityPaths];

    const fn kind(&self) -> DebugType {
        match self {
            Self::Path(_) => DebugType::EntityPaths,
            Self::Goals(_) => DebugType::GoalSelectors,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum DebugUpdate {
    Set(DebugValue),
    Clear(DebugType),
}

impl DebugUpdate {
    #[must_use]
    pub const fn kind(&self) -> DebugType {
        match self {
            Self::Set(value) => value.kind(),
            Self::Clear(kind) => *kind,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum DebugChange {
    Update(DebugUpdate),
    Countdown(PathCountdown),
}

impl DebugChange {
    #[must_use]
    pub const fn kind(&self) -> DebugType {
        match self {
            Self::Update(update) => update.kind(),
            Self::Countdown(_) => DebugType::EntityPaths,
        }
    }
}

impl Encode for DebugUpdate {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.kind().encode(&mut w)?;
        match self {
            Self::Set(value) => {
                true.encode(&mut w)?;
                match value {
                    DebugValue::Path(path) => path.encode(w),
                    DebugValue::Goals(goals) => goals.encode(w),
                }
            }
            Self::Clear(_) => false.encode(w),
        }
    }
}

impl Decode<'_> for DebugUpdate {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let kind = DebugType::decode(r)?;
        if !bool::decode(r)? {
            return Ok(Self::Clear(kind));
        }
        Ok(Self::Set(match kind {
            DebugType::EntityPaths => DebugValue::Path(DebugPath::decode(r)?),
            DebugType::GoalSelectors => DebugValue::Goals(DebugGoals::decode(r)?),
            _ => bail!("the debug type {kind:?} has no typed value"),
        }))
    }
}
