use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_resource::{ResourceLocation, rl};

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

impl GameRuleDefinition {
    #[expect(
        clippy::too_many_lines,
        reason = "one arm per game rule the game ships"
    )]
    pub const fn of(rule: GameRule) -> &'static Self {
        match rule {
            GameRule::AdvanceTime => &GameRuleDefinition {
                category: GameRuleCategory::Updates,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::AdvanceWeather => &GameRuleDefinition {
                category: GameRuleCategory::Updates,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::AllowEnteringNetherUsingPortals => &GameRuleDefinition {
                category: GameRuleCategory::Misc,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::BlockDrops => &GameRuleDefinition {
                category: GameRuleCategory::Drops,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::BlockExplosionDropDecay => &GameRuleDefinition {
                category: GameRuleCategory::Drops,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::CommandBlockOutput => &GameRuleDefinition {
                category: GameRuleCategory::Chat,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::CommandBlocksWork => &GameRuleDefinition {
                category: GameRuleCategory::Misc,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::DrowningDamage => &GameRuleDefinition {
                category: GameRuleCategory::Player,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::ElytraMovementCheck => &GameRuleDefinition {
                category: GameRuleCategory::Player,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::EnderPearlsVanishOnDeath => &GameRuleDefinition {
                category: GameRuleCategory::Player,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::EntityDrops => &GameRuleDefinition {
                category: GameRuleCategory::Drops,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::FallDamage => &GameRuleDefinition {
                category: GameRuleCategory::Player,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::FireDamage => &GameRuleDefinition {
                category: GameRuleCategory::Player,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::FireSpreadRadiusAroundPlayer => &GameRuleDefinition {
                category: GameRuleCategory::Updates,
                value: GameRuleValueType::Int {
                    default: 128,
                    min: -1,
                    max: 2147483647,
                },
                required_features: &[],
            },
            GameRule::ForgiveDeadPlayers => &GameRuleDefinition {
                category: GameRuleCategory::Mobs,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::FreezeDamage => &GameRuleDefinition {
                category: GameRuleCategory::Player,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::GlobalSoundEvents => &GameRuleDefinition {
                category: GameRuleCategory::Misc,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::ImmediateRespawn => &GameRuleDefinition {
                category: GameRuleCategory::Player,
                value: GameRuleValueType::Bool { default: false },
                required_features: &[],
            },
            GameRule::KeepInventory => &GameRuleDefinition {
                category: GameRuleCategory::Player,
                value: GameRuleValueType::Bool { default: false },
                required_features: &[],
            },
            GameRule::LavaSourceConversion => &GameRuleDefinition {
                category: GameRuleCategory::Updates,
                value: GameRuleValueType::Bool { default: false },
                required_features: &[],
            },
            GameRule::LimitedCrafting => &GameRuleDefinition {
                category: GameRuleCategory::Player,
                value: GameRuleValueType::Bool { default: false },
                required_features: &[],
            },
            GameRule::LocatorBar => &GameRuleDefinition {
                category: GameRuleCategory::Player,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::LogAdminCommands => &GameRuleDefinition {
                category: GameRuleCategory::Chat,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::MaxBlockModifications => &GameRuleDefinition {
                category: GameRuleCategory::Misc,
                value: GameRuleValueType::Int {
                    default: 32768,
                    min: 1,
                    max: 2147483647,
                },
                required_features: &[],
            },
            GameRule::MaxCommandForks => &GameRuleDefinition {
                category: GameRuleCategory::Misc,
                value: GameRuleValueType::Int {
                    default: 65536,
                    min: 0,
                    max: 2147483647,
                },
                required_features: &[],
            },
            GameRule::MaxCommandSequenceLength => &GameRuleDefinition {
                category: GameRuleCategory::Misc,
                value: GameRuleValueType::Int {
                    default: 65536,
                    min: 0,
                    max: 2147483647,
                },
                required_features: &[],
            },
            GameRule::MaxEntityCramming => &GameRuleDefinition {
                category: GameRuleCategory::Mobs,
                value: GameRuleValueType::Int {
                    default: 24,
                    min: 0,
                    max: 2147483647,
                },
                required_features: &[],
            },
            GameRule::MaxMinecartSpeed => &GameRuleDefinition {
                category: GameRuleCategory::Misc,
                value: GameRuleValueType::Int {
                    default: 8,
                    min: 1,
                    max: 1000,
                },
                required_features: &[rl!("minecraft:minecart_improvements")],
            },
            GameRule::MaxSnowAccumulationHeight => &GameRuleDefinition {
                category: GameRuleCategory::Updates,
                value: GameRuleValueType::Int {
                    default: 1,
                    min: 0,
                    max: 8,
                },
                required_features: &[],
            },
            GameRule::MobDrops => &GameRuleDefinition {
                category: GameRuleCategory::Drops,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::MobExplosionDropDecay => &GameRuleDefinition {
                category: GameRuleCategory::Drops,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::MobGriefing => &GameRuleDefinition {
                category: GameRuleCategory::Mobs,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::NaturalHealthRegeneration => &GameRuleDefinition {
                category: GameRuleCategory::Player,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::PlayerMovementCheck => &GameRuleDefinition {
                category: GameRuleCategory::Player,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::PlayersNetherPortalCreativeDelay => &GameRuleDefinition {
                category: GameRuleCategory::Player,
                value: GameRuleValueType::Int {
                    default: 0,
                    min: 0,
                    max: 2147483647,
                },
                required_features: &[],
            },
            GameRule::PlayersNetherPortalDefaultDelay => &GameRuleDefinition {
                category: GameRuleCategory::Player,
                value: GameRuleValueType::Int {
                    default: 80,
                    min: 0,
                    max: 2147483647,
                },
                required_features: &[],
            },
            GameRule::PlayersSleepingPercentage => &GameRuleDefinition {
                category: GameRuleCategory::Player,
                value: GameRuleValueType::Int {
                    default: 100,
                    min: 0,
                    max: 2147483647,
                },
                required_features: &[],
            },
            GameRule::ProjectilesCanBreakBlocks => &GameRuleDefinition {
                category: GameRuleCategory::Drops,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::Pvp => &GameRuleDefinition {
                category: GameRuleCategory::Player,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::Raids => &GameRuleDefinition {
                category: GameRuleCategory::Mobs,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::RandomTickSpeed => &GameRuleDefinition {
                category: GameRuleCategory::Updates,
                value: GameRuleValueType::Int {
                    default: 3,
                    min: 0,
                    max: 2147483647,
                },
                required_features: &[],
            },
            GameRule::ReducedDebugInfo => &GameRuleDefinition {
                category: GameRuleCategory::Misc,
                value: GameRuleValueType::Bool { default: false },
                required_features: &[],
            },
            GameRule::RespawnRadius => &GameRuleDefinition {
                category: GameRuleCategory::Player,
                value: GameRuleValueType::Int {
                    default: 10,
                    min: 0,
                    max: 2147483647,
                },
                required_features: &[],
            },
            GameRule::SendCommandFeedback => &GameRuleDefinition {
                category: GameRuleCategory::Chat,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::ShowAdvancementMessages => &GameRuleDefinition {
                category: GameRuleCategory::Chat,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::ShowDeathMessages => &GameRuleDefinition {
                category: GameRuleCategory::Chat,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::SpawnMobs => &GameRuleDefinition {
                category: GameRuleCategory::Spawning,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::SpawnMonsters => &GameRuleDefinition {
                category: GameRuleCategory::Spawning,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::SpawnPatrols => &GameRuleDefinition {
                category: GameRuleCategory::Spawning,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::SpawnPhantoms => &GameRuleDefinition {
                category: GameRuleCategory::Spawning,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::SpawnWanderingTraders => &GameRuleDefinition {
                category: GameRuleCategory::Spawning,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::SpawnWardens => &GameRuleDefinition {
                category: GameRuleCategory::Spawning,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::SpawnerBlocksWork => &GameRuleDefinition {
                category: GameRuleCategory::Misc,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::SpectatorsGenerateChunks => &GameRuleDefinition {
                category: GameRuleCategory::Player,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::SpreadVines => &GameRuleDefinition {
                category: GameRuleCategory::Updates,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::TntExplodes => &GameRuleDefinition {
                category: GameRuleCategory::Misc,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
            GameRule::TntExplosionDropDecay => &GameRuleDefinition {
                category: GameRuleCategory::Drops,
                value: GameRuleValueType::Bool { default: false },
                required_features: &[],
            },
            GameRule::UniversalAnger => &GameRuleDefinition {
                category: GameRuleCategory::Mobs,
                value: GameRuleValueType::Bool { default: false },
                required_features: &[],
            },
            GameRule::WaterSourceConversion => &GameRuleDefinition {
                category: GameRuleCategory::Updates,
                value: GameRuleValueType::Bool { default: true },
                required_features: &[],
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;

    #[test]
    fn every_rule_reads_its_dumped_definition() {
        let cases = [
            (
                GameRule::AdvanceTime,
                GameRuleCategory::Updates,
                GameRuleValueType::Bool { default: true },
            ),
            (
                GameRule::MaxSnowAccumulationHeight,
                GameRuleCategory::Updates,
                GameRuleValueType::Int {
                    default: 1,
                    min: 0,
                    max: 8,
                },
            ),
            (
                GameRule::RandomTickSpeed,
                GameRuleCategory::Updates,
                GameRuleValueType::Int {
                    default: 3,
                    min: 0,
                    max: i32::MAX,
                },
            ),
        ];
        for (rule, category, value) in cases {
            let definition = GameRuleDefinition::of(rule);
            assert_eq!(
                (definition.category, definition.value),
                (category, value),
                "{rule:?}"
            );
        }
        let gated: Vec<_> = GameRule::ALL
            .iter()
            .filter(|rule| !GameRuleDefinition::of(**rule).required_features.is_empty())
            .collect();
        assert_eq!(gated, [&GameRule::MaxMinecartSpeed]);
    }
}
