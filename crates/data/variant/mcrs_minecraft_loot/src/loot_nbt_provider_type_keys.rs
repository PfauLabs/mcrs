use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum LootNbtProviderType;
    Storage = "minecraft:storage",
    Context = "minecraft:context",
}

impl Registered for LootNbtProviderType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:loot_nbt_provider_type"));
}
