use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_registries::static_registry! {
    pub enum TestEnvironmentDefinitionType;
    AllOf = "minecraft:all_of",
    ClockTime = "minecraft:clock_time",
    Difficulty = "minecraft:difficulty",
    Function = "minecraft:function",
    GameRules = "minecraft:game_rules",
    TimelineAttributes = "minecraft:timeline_attributes",
    Weather = "minecraft:weather",
}

impl Registered for TestEnvironmentDefinitionType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:test_environment_definition_type"));
}
