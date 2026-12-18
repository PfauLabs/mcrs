use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum LootScoreProviderType;
    Fixed = "minecraft:fixed",
    Context = "minecraft:context",
}

impl Registered for LootScoreProviderType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:loot_score_provider_type"));
}
