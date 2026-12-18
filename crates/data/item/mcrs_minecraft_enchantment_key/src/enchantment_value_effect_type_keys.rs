use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum EnchantmentValueEffectType;
    Add = "minecraft:add",
    AllOf = "minecraft:all_of",
    Multiply = "minecraft:multiply",
    RemoveBinomial = "minecraft:remove_binomial",
    Exponential = "minecraft:exponential",
    Set = "minecraft:set",
}

impl Registered for EnchantmentValueEffectType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:enchantment_value_effect_type"));
}
