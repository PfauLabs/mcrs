use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum EnchantmentLevelBasedValueType;
    Clamped = "minecraft:clamped",
    Fraction = "minecraft:fraction",
    LevelsSquared = "minecraft:levels_squared",
    Linear = "minecraft:linear",
    Exponent = "minecraft:exponent",
    Lookup = "minecraft:lookup",
}

impl Registered for EnchantmentLevelBasedValueType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:enchantment_level_based_value_type"));
}
