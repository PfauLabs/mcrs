use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum EnchantmentProviderType;
    ByCost = "minecraft:by_cost",
    ByCostWithDifficulty = "minecraft:by_cost_with_difficulty",
    Single = "minecraft:single",
}

impl Registered for EnchantmentProviderType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:enchantment_provider_type"));
}
