use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_registries::static_registry! {
    pub enum RuleTestType;
    AllOf = "minecraft:all_of",
    AlwaysTrue = "minecraft:always_true",
    AnyOf = "minecraft:any_of",
    BlockMatch = "minecraft:block_match",
    BlockstateMatch = "minecraft:blockstate_match",
    HeightMatch = "minecraft:height_match",
    Not = "minecraft:not",
    RandomBlockMatch = "minecraft:random_block_match",
    RandomBlockstateMatch = "minecraft:random_blockstate_match",
    TagMatch = "minecraft:tag_match",
}

impl Registered for RuleTestType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:rule_test_type"));
}
