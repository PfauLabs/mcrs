use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_registries::static_registry! {
    pub enum MaterialRuleType;
    Block = "minecraft:block",
    Bandlands = "minecraft:bandlands",
    Sequence = "minecraft:sequence",
    Condition = "minecraft:condition",
    OreVein = "minecraft:ore_vein",
}

impl Registered for MaterialRuleType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:worldgen/material_rule_type"));
}
