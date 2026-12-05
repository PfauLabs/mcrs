use mcrs_minecraft_resource::ResourceLocation;

use crate::{GameRule, GameRuleDefinition, McrsGameRule};

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum AnyGameRule {
    Vanilla(GameRule),
    Mcrs(McrsGameRule),
}

impl From<GameRule> for AnyGameRule {
    #[inline]
    fn from(rule: GameRule) -> Self {
        Self::Vanilla(rule)
    }
}

impl From<McrsGameRule> for AnyGameRule {
    #[inline]
    fn from(rule: McrsGameRule) -> Self {
        Self::Mcrs(rule)
    }
}

impl AnyGameRule {
    #[must_use]
    pub const fn location(self) -> ResourceLocation<'static> {
        match self {
            Self::Vanilla(r) => r.location(),
            Self::Mcrs(r) => r.location(),
        }
    }

    #[must_use]
    pub const fn definition(self) -> &'static GameRuleDefinition {
        match self {
            Self::Vanilla(r) => r.definition(),
            Self::Mcrs(r) => r.definition(),
        }
    }

    #[must_use]
    pub fn from_location(location: &ResourceLocation<'_>) -> Option<Self> {
        if location.namespace() == "minecraft" {
            GameRule::get(*location).map(Self::Vanilla)
        } else if location.namespace() == "mcrs" {
            McrsGameRule::get(*location).map(Self::Mcrs)
        } else {
            None
        }
    }
}
