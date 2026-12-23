use mcrs_minecraft_resource::ResourceLocation;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameRuleCategory {
    Player,
    Mobs,
    Spawning,
    Drops,
    Updates,
    Chat,
    Misc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameRuleValueType {
    Bool { default: bool },
    Int { default: i32, min: i32, max: i32 },
}

impl GameRuleValueType {
    #[must_use]
    pub const fn accepts(self, value: i32) -> bool {
        match self {
            Self::Bool { .. } => value == 0 || value == 1,
            Self::Int { min, max, .. } => min <= value && value <= max,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameRuleDefinition {
    pub category: GameRuleCategory,
    pub value: GameRuleValueType,
    pub required_features: &'static [ResourceLocation<'static>],
}
